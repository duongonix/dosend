//! Windows BLE advertiser, GATT bootstrap server, and peer bootstrap reader.
use std::{
    collections::HashMap,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use flume::{Receiver, Sender};
use windows::{
    Devices::Bluetooth::{
        Advertisement::{
            BluetoothLEAdvertisement, BluetoothLEAdvertisementBytePattern,
            BluetoothLEAdvertisementDataSection, BluetoothLEAdvertisementFilter,
            BluetoothLEAdvertisementPublisher, BluetoothLEAdvertisementPublisherStatus,
            BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
            BluetoothLEScanningMode,
        },
        GenericAttributeProfile::{
            GattCharacteristicProperties, GattCommunicationStatus, GattDeviceService,
            GattLocalCharacteristicParameters, GattProtectionLevel, GattServiceProvider,
        },
    },
    Foundation::TypedEventHandler,
    Storage::Streams::{DataReader, DataWriter},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    core::GUID,
};

use super::ble::{self, BOOTSTRAP_CHARACTERISTIC_UUID, Beacon, BootstrapInfo, SERVICE_UUID};

const PEER_QUEUE_CAPACITY: usize = 32;
const RECENT_PEER_LIFETIME: Duration = Duration::from_secs(20);
const ROTATE_INTERVAL: Duration = Duration::from_secs(600);

enum Command {
    Stop,
}

pub(super) struct WindowsBleProvider {
    peers: Receiver<BootstrapInfo>,
    commands: mpsc::Sender<Command>,
    worker: Option<thread::JoinHandle<()>>,
}

impl WindowsBleProvider {
    pub fn start(info: BootstrapInfo, visible: bool) -> Result<Self, String> {
        let capabilities = info.capabilities;
        let bytes = info.encode().map_err(str::to_owned)?;
        if bytes.len() > 480 {
            return Err("ble_bootstrap_exceeds_att_payload".to_owned());
        }
        let (peers_tx, peers) = flume::bounded(PEER_QUEUE_CAPACITY);
        let (commands, command_rx) = mpsc::channel();
        let (startup_tx, startup_rx) = mpsc::sync_channel(1);
        let startup_error = startup_tx.clone();
        let worker = thread::Builder::new()
            .name("dosend-win-radio".to_owned())
            .spawn(move || {
                if let Err(error) = radio_worker(
                    bytes,
                    capabilities,
                    visible,
                    peers_tx,
                    command_rx,
                    startup_tx,
                ) {
                    let _ = startup_error.send(Err(error.clone()));
                    log::warn!("Windows BLE provider stopped: {error}");
                }
            })
            .map_err(|error| format!("ble_worker:{error}"))?;
        match startup_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                let _ = commands.send(Command::Stop);
                let _ = worker.join();
                return Err(error);
            }
            Err(error) => {
                let _ = commands.send(Command::Stop);
                return Err(format!("ble_startup:{error}"));
            }
        }
        Ok(Self {
            peers,
            commands,
            worker: Some(worker),
        })
    }

    pub fn try_recv(&self) -> Result<BootstrapInfo, flume::TryRecvError> {
        self.peers.try_recv()
    }
}

impl Drop for WindowsBleProvider {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn radio_worker(
    bootstrap: Vec<u8>,
    capabilities: u8,
    visible: bool,
    peers: Sender<BootstrapInfo>,
    commands: mpsc::Receiver<Command>,
    startup: mpsc::SyncSender<Result<(), String>>,
) -> Result<(), String> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
        .map_err(|error| format!("winrt_initialize:{error}"))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("radio_runtime:{error}"))?;
    let (watcher, received, token) = start_radio()?;
    let mut gatt = if visible {
        Some(runtime.block_on(start_gatt(bootstrap.clone()))?)
    } else {
        None
    };
    let mut publisher = if visible {
        Some(start_advertisement(
            Beacon::fresh(capabilities).map_err(str::to_owned)?,
        )?)
    } else {
        None
    };
    let _ = startup.send(Ok(()));
    let mut last_seen = HashMap::<u64, Instant>::new();
    let mut rotate_at = Instant::now() + ROTATE_INTERVAL;
    loop {
        match commands.recv_timeout(Duration::from_millis(100)) {
            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        while let Ok(address) = received.try_recv() {
            let fresh = last_seen
                .get(&address)
                .is_none_or(|seen| now.duration_since(*seen) >= RECENT_PEER_LIFETIME);
            if !fresh {
                continue;
            }
            last_seen.insert(address, now);
            match runtime.block_on(read_bootstrap(address)) {
                Ok(info) => {
                    let _ = peers.try_send(info);
                }
                Err(error) => log::debug!("BLE bootstrap read failed: {error}"),
            }
        }
        last_seen.retain(|_, seen| now.duration_since(*seen) < RECENT_PEER_LIFETIME);
        if now >= rotate_at {
            if let Some(current) = publisher.take() {
                let _ = current.Stop();
            }
            publisher = if gatt.is_some() {
                Some(start_advertisement(
                    Beacon::fresh(capabilities).map_err(str::to_owned)?,
                )?)
            } else {
                None
            };
            rotate_at = now + ROTATE_INTERVAL;
        }
    }
    if let Some(publisher) = publisher {
        let _ = publisher.Stop();
    }
    if let Some(provider) = gatt.take() {
        let _ = provider.StopAdvertising();
    }
    let _ = watcher.Stop();
    let _ = watcher.RemoveReceived(token);
    drop(received);
    Ok(())
}

fn start_radio() -> Result<(BluetoothLEAdvertisementWatcher, Receiver<u64>, i64), String> {
    let (received_tx, received_rx) = flume::bounded(64);
    let watcher =
        BluetoothLEAdvertisementWatcher::new().map_err(|error| format!("ble_watcher:{error}"))?;
    watcher
        .SetScanningMode(BluetoothLEScanningMode::Active)
        .map_err(|error| format!("ble_scanning_mode:{error}"))?;
    let filter =
        BluetoothLEAdvertisementFilter::new().map_err(|error| format!("ble_filter:{error}"))?;
    let pattern_bytes = SERVICE_UUID.to_bytes_le();
    let writer = DataWriter::new().map_err(|error| format!("ble_filter:{error}"))?;
    writer
        .WriteBytes(&pattern_bytes)
        .map_err(|error| format!("ble_filter:{error}"))?;
    let pattern = BluetoothLEAdvertisementBytePattern::Create(
        0x21,
        0,
        &writer
            .DetachBuffer()
            .map_err(|error| format!("ble_filter:{error}"))?,
    )
    .map_err(|error| format!("ble_filter:{error}"))?;
    filter
        .BytePatterns()
        .map_err(|error| format!("ble_filter:{error}"))?
        .Append(&pattern)
        .map_err(|error| format!("ble_filter:{error}"))?;
    watcher
        .SetAdvertisementFilter(&filter)
        .map_err(|error| format!("ble_filter:{error}"))?;
    let received_tx = received_tx.clone();
    let handler = TypedEventHandler::<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    >::new(move |_, args| {
        if let Some(args) = args.as_ref() {
            let address = args.BluetoothAddress().unwrap_or_default();
            if address != 0 && is_dosend_beacon(&args.Advertisement()?) {
                let _ = received_tx.try_send(address);
            }
        }
        Ok(())
    });
    let token = watcher
        .Received(&handler)
        .map_err(|error| format!("ble_subscribe:{error}"))?;
    watcher
        .Start()
        .map_err(|error| format!("ble_scan_start:{error}"))?;
    Ok((watcher, received_rx, token))
}

fn start_advertisement(beacon: Beacon) -> Result<BluetoothLEAdvertisementPublisher, String> {
    let publisher = BluetoothLEAdvertisementPublisher::new()
        .map_err(|error| format!("ble_publisher:{error}"))?;
    let advertisement = publisher
        .Advertisement()
        .map_err(|error| format!("ble_publisher_advertisement:{error}"))?;
    let mut service_data = SERVICE_UUID.to_bytes_le().to_vec();
    service_data.extend_from_slice(&beacon.encode_advertisement().map_err(str::to_owned)?[21..]);
    let writer = DataWriter::new().map_err(|error| format!("ble_data_writer:{error}"))?;
    writer
        .WriteBytes(&service_data)
        .map_err(|error| format!("ble_service_data:{error}"))?;
    let section = BluetoothLEAdvertisementDataSection::Create(
        0x21,
        &writer
            .DetachBuffer()
            .map_err(|error| format!("ble_service_data:{error}"))?,
    )
    .map_err(|error| format!("ble_service_data:{error}"))?;
    advertisement
        .DataSections()
        .map_err(|error| format!("ble_advertisement_data:{error}"))?
        .Append(&section)
        .map_err(|error| format!("ble_advertisement_data:{error}"))?;
    publisher
        .Start()
        .map_err(|error| format!("ble_advertise_start:{error}"))?;
    if publisher.Status().ok() != Some(BluetoothLEAdvertisementPublisherStatus::Started) {
        return Err("ble_adapter_unavailable".to_owned());
    }
    Ok(publisher)
}

async fn start_gatt(bootstrap: Vec<u8>) -> Result<GattServiceProvider, String> {
    let provider = GattServiceProvider::CreateAsync(guid(SERVICE_UUID.as_u128()))
        .map_err(|error| format!("gatt_service_create:{error}"))?
        .await
        .map_err(|error| format!("gatt_service_create:{error}"))?
        .ServiceProvider()
        .map_err(|error| format!("gatt_service_create:{error}"))?;
    let parameters = GattLocalCharacteristicParameters::new()
        .map_err(|error| format!("gatt_characteristic_parameters:{error}"))?;
    parameters
        .SetCharacteristicProperties(GattCharacteristicProperties::Read)
        .map_err(|error| format!("gatt_characteristic_properties:{error}"))?;
    parameters
        .SetReadProtectionLevel(GattProtectionLevel::Plain)
        .map_err(|error| format!("gatt_characteristic_security:{error}"))?;
    let writer = DataWriter::new().map_err(|error| format!("gatt_value:{error}"))?;
    writer
        .WriteBytes(&bootstrap)
        .map_err(|error| format!("gatt_value:{error}"))?;
    parameters
        .SetStaticValue(
            &writer
                .DetachBuffer()
                .map_err(|error| format!("gatt_value:{error}"))?,
        )
        .map_err(|error| format!("gatt_value:{error}"))?;
    let characteristic = provider
        .Service()
        .map_err(|error| format!("gatt_service:{error}"))?
        .CreateCharacteristicAsync(guid(BOOTSTRAP_CHARACTERISTIC_UUID.as_u128()), &parameters)
        .map_err(|error| format!("gatt_characteristic_create:{error}"))?
        .await
        .map_err(|error| format!("gatt_characteristic_create:{error}"))?
        .Characteristic()
        .map_err(|error| format!("gatt_characteristic_create:{error}"))?;
    let _ = characteristic;
    provider
        .StartAdvertising()
        .map_err(|error| format!("gatt_advertise_start:{error}"))?;
    Ok(provider)
}

fn is_dosend_beacon(advertisement: &BluetoothLEAdvertisement) -> bool {
    let Ok(sections) = advertisement.DataSections() else {
        return false;
    };
    let Ok(size) = sections.Size() else {
        return false;
    };
    (0..size).any(|index| {
        sections
            .GetAt(index)
            .ok()
            .filter(|section| section.DataType().ok() == Some(0x21))
            .and_then(|section| section.Data().ok())
            .and_then(|buffer| {
                let reader = DataReader::FromBuffer(&buffer).ok()?;
                let length = usize::try_from(buffer.Length().ok()?).ok()?;
                let mut bytes = vec![0; length];
                reader.ReadBytes(&mut bytes).ok()?;
                (bytes.len() >= 16).then(|| bytes[16..].to_vec())
            })
            .is_some_and(|data| Beacon::decode_advertisement(&wrap_service_data(&data)).is_ok())
    })
}

fn wrap_service_data(payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(24);
    bytes.extend_from_slice(&[0x19, 0x21]);
    bytes.extend_from_slice(&SERVICE_UUID.to_bytes_le());
    bytes.extend_from_slice(payload);
    bytes
}

async fn read_bootstrap(address: u64) -> Result<BootstrapInfo, String> {
    let device = windows::Devices::Bluetooth::BluetoothLEDevice::FromBluetoothAddressAsync(address)
        .map_err(|error| format!("gatt_connect:{error}"))?
        .await
        .map_err(|error| format!("gatt_connect:{error}"))?;
    let result = read_device_bootstrap(&device).await;
    let _ = device.Close();
    result
}

async fn read_device_bootstrap(
    device: &windows::Devices::Bluetooth::BluetoothLEDevice,
) -> Result<BootstrapInfo, String> {
    let services = device
        .GetGattServicesForUuidAsync(guid(SERVICE_UUID.as_u128()))
        .map_err(|error| format!("gatt_services:{error}"))?
        .await
        .map_err(|error| format!("gatt_services:{error}"))?;
    if services.Status().ok() != Some(GattCommunicationStatus::Success) {
        return Err("gatt_service_unavailable".to_owned());
    }
    let service: GattDeviceService = services
        .Services()
        .map_err(|error| format!("gatt_services:{error}"))?
        .GetAt(0)
        .map_err(|error| format!("gatt_service_missing:{error}"))?;
    let characteristics = service
        .GetCharacteristicsForUuidAsync(guid(BOOTSTRAP_CHARACTERISTIC_UUID.as_u128()))
        .map_err(|error| format!("gatt_characteristics:{error}"))?
        .await
        .map_err(|error| format!("gatt_characteristics:{error}"))?;
    if characteristics.Status().ok() != Some(GattCommunicationStatus::Success) {
        return Err("gatt_characteristic_unavailable".to_owned());
    }
    let characteristic = characteristics
        .Characteristics()
        .map_err(|error| format!("gatt_characteristics:{error}"))?
        .GetAt(0)
        .map_err(|error| format!("gatt_characteristic_missing:{error}"))?;
    let read = characteristic
        .ReadValueAsync()
        .map_err(|error| format!("gatt_read:{error}"))?
        .await
        .map_err(|error| format!("gatt_read:{error}"))?;
    if read.Status().ok() != Some(GattCommunicationStatus::Success) {
        return Err("gatt_read_rejected".to_owned());
    }
    let buffer = read.Value().map_err(|error| format!("gatt_read:{error}"))?;
    let length = buffer
        .Length()
        .map_err(|error| format!("gatt_read:{error}"))? as usize;
    if length == 0 || length > ble::MAX_BOOTSTRAP_BYTES {
        return Err("gatt_bootstrap_size".to_owned());
    }
    let reader = DataReader::FromBuffer(&buffer).map_err(|error| format!("gatt_read:{error}"))?;
    let mut bytes = vec![0; length];
    reader
        .ReadBytes(&mut bytes)
        .map_err(|error| format!("gatt_read:{error}"))?;
    BootstrapInfo::decode(&bytes).map_err(str::to_owned)
}

fn guid(value: u128) -> GUID {
    GUID::from_u128(value)
}
