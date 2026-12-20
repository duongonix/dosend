package com.dosend.radio;

import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothGatt;
import android.bluetooth.BluetoothGattCallback;
import android.bluetooth.BluetoothGattCharacteristic;
import android.bluetooth.BluetoothGattServer;
import android.bluetooth.BluetoothGattServerCallback;
import android.bluetooth.BluetoothGattService;
import android.bluetooth.BluetoothManager;
import android.bluetooth.BluetoothProfile;
import android.bluetooth.le.AdvertiseCallback;
import android.bluetooth.le.AdvertiseData;
import android.bluetooth.le.AdvertiseSettings;
import android.bluetooth.le.BluetoothLeAdvertiser;
import android.bluetooth.le.BluetoothLeScanner;
import android.bluetooth.le.ScanCallback;
import android.bluetooth.le.ScanFilter;
import android.bluetooth.le.ScanResult;
import android.bluetooth.le.ScanSettings;
import android.content.Context;
import android.content.BroadcastReceiver;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelUuid;
import java.security.SecureRandom;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Map;
import java.util.HashMap;
import java.util.UUID;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import java.util.concurrent.ConcurrentHashMap;

final class AndroidBleRadio {
    private static final UUID SERVICE = UUID.fromString("5bf00001-9d5b-4e9f-aa6e-83f32f800001");
    private static final UUID BOOTSTRAP = UUID.fromString("5bf00002-9d5b-4e9f-aa6e-83f32f800001");
    private static final long PEER_TTL_MS = 20_000L;
    private static final int MAX_GATT_CLIENTS = 4;
    private static final long BEACON_ROTATION_MS = 600_000L;
    private static final Pattern CAPABILITIES = Pattern.compile("\\\"capabilities\\\":(\\d+)");

    private final Context context;
    private boolean visible;
    private volatile byte[] bootstrap;
    private volatile BluetoothGattCharacteristic bootstrapCharacteristic;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Map<String, Long> seen = new ConcurrentHashMap<>();
    private final Map<String, BluetoothGatt> clients = new ConcurrentHashMap<>();
    private final Map<String, Integer> mtus = new HashMap<>();
    private BluetoothAdapter adapter;
    private BluetoothManager manager;
    private BluetoothLeScanner scanner;
    private BluetoothLeAdvertiser advertiser;
    private BluetoothGattServer server;
    private BroadcastReceiver stateReceiver;
    private boolean receiverRegistered;
    private boolean scanning;
    private boolean advertising;
    private byte[] beacon;

    AndroidBleRadio(Context context, String bootstrapJson, boolean visible) {
        this.context = context;
        this.visible = visible;
        this.bootstrap = bootstrapJson.getBytes(StandardCharsets.UTF_8);
        this.beacon = newBeacon(bootstrapJson);
    }

    synchronized void updateBootstrap(String bootstrapJson) {
        byte[] next = bootstrapJson.getBytes(StandardCharsets.UTF_8);
        if (next.length > 512) return;
        bootstrap = next;
        if (bootstrapCharacteristic != null) bootstrapCharacteristic.setValue(next);
        if (visible && advertiser != null && advertising) rotateBeacon();
    }

    synchronized void setVisible(boolean next) {
        if (visible == next) return;
        visible = next;
        if (!visible) {
            handler.removeCallbacks(beaconRotation);
            try {
                if (advertising && advertiser != null) advertiser.stopAdvertising(advertiseCallback);
            } catch (SecurityException ignored) { }
            advertising = false;
            if (server != null) server.close();
            server = null;
            bootstrapCharacteristic = null;
        } else if (manager != null && adapter != null && adapter.isEnabled()) {
            startServer(manager);
        }
    }

    synchronized boolean start() {
        try {
            manager = (BluetoothManager) context.getSystemService(Context.BLUETOOTH_SERVICE);
            adapter = manager == null ? null : manager.getAdapter();
            if (adapter == null) return false;
            registerStateReceiver();
            if (!adapter.isEnabled()) return true;
            return startRadios(manager);
        } catch (SecurityException | IllegalStateException error) {
            return false;
        }
    }

    private boolean startRadios(BluetoothManager manager) {
        try {
            boolean started = false;
            scanner = adapter.getBluetoothLeScanner();
            advertiser = adapter.getBluetoothLeAdvertiser();
            if (scanner != null) started |= startScan();
            if (visible && advertiser != null && bootstrap.length <= 512) started |= startServer(manager);
            return started;
        } catch (SecurityException | IllegalStateException error) {
            return false;
        }
    }

    private void registerStateReceiver() {
        if (receiverRegistered) return;
        stateReceiver = new BroadcastReceiver() {
            @Override public void onReceive(Context ignored, Intent intent) {
                int state = intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR);
                synchronized (AndroidBleRadio.this) {
                    if (state == BluetoothAdapter.STATE_ON && adapter != null) {
                        BluetoothManager manager = (BluetoothManager) context.getSystemService(Context.BLUETOOTH_SERVICE);
                        if (manager != null) {
                            AndroidBleRadio.this.manager = manager;
                            startRadios(manager);
                        }
                    } else if (state == BluetoothAdapter.STATE_TURNING_OFF || state == BluetoothAdapter.STATE_OFF) {
                        stopRadios();
                    }
                }
            }
        };
        IntentFilter filter = new IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED);
        if (Build.VERSION.SDK_INT >= 33) context.registerReceiver(stateReceiver, filter, Context.RECEIVER_EXPORTED);
        else context.registerReceiver(stateReceiver, filter);
        receiverRegistered = true;
    }

    private boolean startScan() {
        // Both platforms advertise UUID-tagged service data, not a service UUID list.
        ScanFilter filter = new ScanFilter.Builder()
                .setServiceData(new ParcelUuid(SERVICE), new byte[] {1}).build();
        ScanSettings settings = new ScanSettings.Builder()
                .setScanMode(ScanSettings.SCAN_MODE_BALANCED).build();
        scanner.startScan(Arrays.asList(filter), settings, scanCallback);
        scanning = true;
        return true;
    }

    private boolean startServer(BluetoothManager manager) {
        if (server != null) return true;
        server = manager.openGattServer(context, serverCallback);
        if (server == null) return false;
        BluetoothGattService service = new BluetoothGattService(SERVICE, BluetoothGattService.SERVICE_TYPE_PRIMARY);
        BluetoothGattCharacteristic characteristic = new BluetoothGattCharacteristic(
                BOOTSTRAP, BluetoothGattCharacteristic.PROPERTY_READ,
                BluetoothGattCharacteristic.PERMISSION_READ);
        characteristic.setValue(bootstrap);
        bootstrapCharacteristic = characteristic;
        service.addCharacteristic(characteristic);
        if (!server.addService(service)) return false;
        return true;
    }

    private synchronized void startAdvertisement() {
        if (!visible || advertiser == null || advertising || beacon == null) return;
        AdvertiseSettings settings = new AdvertiseSettings.Builder()
                .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_BALANCED)
                .setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_MEDIUM)
                .setConnectable(true).build();
        AdvertiseData data = new AdvertiseData.Builder().addServiceData(new ParcelUuid(SERVICE), beacon)
                .setIncludeDeviceName(false).build();
        advertiser.startAdvertising(settings, data, advertiseCallback);
        advertising = true;
    }

    private synchronized void rotateBeacon() {
        if (advertiser == null || !visible) return;
        try { if (advertising) advertiser.stopAdvertising(advertiseCallback); } catch (SecurityException ignored) { }
        advertising = false;
        beacon = newBeacon(new String(bootstrap, StandardCharsets.UTF_8));
        startAdvertisement();
        handler.removeCallbacks(beaconRotation);
        handler.postDelayed(beaconRotation, BEACON_ROTATION_MS);
    }

    private final Runnable beaconRotation = this::rotateBeacon;

    private static byte[] newBeacon(String bootstrapJson) {
        int capabilities = 0;
        Matcher matcher = CAPABILITIES.matcher(bootstrapJson);
        if (matcher.find()) {
            try { capabilities = Integer.parseInt(matcher.group(1)) & 3; }
            catch (NumberFormatException ignored) { }
        }
        if (capabilities == 0) return null;
        byte[] value = new byte[8];
        value[0] = 1;
        value[1] = (byte) capabilities;
        byte[] id = new byte[6];
        new SecureRandom().nextBytes(id);
        System.arraycopy(id, 0, value, 2, id.length);
        return value;
    }

    private final ScanCallback scanCallback = new ScanCallback() {
        @Override public void onScanResult(int callbackType, ScanResult result) {
            byte[] payload = result.getScanRecord() == null ? null
                    : result.getScanRecord().getServiceData(new ParcelUuid(SERVICE));
            if (payload == null || payload.length != 8 || payload[0] != 1 || (payload[1] & 3) == 0) return;
            String address = result.getDevice().getAddress();
            long now = System.currentTimeMillis();
            Long previous = seen.get(address);
            seen.entrySet().removeIf(entry -> now - entry.getValue() > PEER_TTL_MS);
            if (previous != null && now - previous < PEER_TTL_MS) return;
            seen.put(address, now);
            if (clients.size() >= MAX_GATT_CLIENTS) return;
            connectGatt(result.getDevice());
        }
        @Override public void onScanFailed(int errorCode) {
            DosendRadio.publish("E:ble_scan:" + errorCode);
        }
    };

    private void connectGatt(BluetoothDevice device) {
        try {
            BluetoothGatt gatt = device.connectGatt(context, false, new BluetoothGattCallback() {
                @Override public void onConnectionStateChange(BluetoothGatt current, int status, int state) {
                    if (state == BluetoothProfile.STATE_CONNECTED) current.discoverServices();
                    else closeClient(current);
                }
                @Override public void onServicesDiscovered(BluetoothGatt current, int status) {
                    if (status != BluetoothGatt.GATT_SUCCESS) { closeClient(current); return; }
                    BluetoothGattService service = current.getService(SERVICE);
                    BluetoothGattCharacteristic characteristic = service == null ? null : service.getCharacteristic(BOOTSTRAP);
                    if (characteristic == null || !current.readCharacteristic(characteristic)) closeClient(current);
                }
                @Override public void onCharacteristicRead(BluetoothGatt current,
                        BluetoothGattCharacteristic characteristic, int status) {
                    handleRead(current, characteristic, status, characteristic.getValue());
                }
                @Override public void onCharacteristicRead(BluetoothGatt current,
                        BluetoothGattCharacteristic characteristic, byte[] value, int status) {
                    handleRead(current, characteristic, status, value);
                }
                @Override public void onMtuChanged(BluetoothGatt current, int mtu, int status) {
                    synchronized (mtus) { mtus.put(current.getDevice().getAddress(), mtu); }
                }
            }, BluetoothDevice.TRANSPORT_LE);
            if (gatt != null) clients.put(device.getAddress(), gatt);
        } catch (SecurityException | IllegalStateException ignored) { }
    }

    private void handleRead(BluetoothGatt gatt, BluetoothGattCharacteristic characteristic,
            int status, byte[] value) {
        if (status == BluetoothGatt.GATT_SUCCESS && characteristic.getUuid().equals(BOOTSTRAP)
                && value != null && value.length > 0 && value.length <= 4096) {
            DosendRadio.publish("B:" + new String(value, StandardCharsets.UTF_8));
        }
        closeClient(gatt);
    }

    private void closeClient(BluetoothGatt gatt) {
        String address = gatt.getDevice().getAddress();
        clients.remove(address);
        synchronized (mtus) { mtus.remove(address); }
        try { gatt.disconnect(); gatt.close(); } catch (SecurityException ignored) { }
    }

    private final BluetoothGattServerCallback serverCallback = new BluetoothGattServerCallback() {
        @Override public void onServiceAdded(int status, BluetoothGattService service) {
            if (status == BluetoothGatt.GATT_SUCCESS && service.getUuid().equals(SERVICE)) {
                startAdvertisement();
                handler.postDelayed(beaconRotation, BEACON_ROTATION_MS);
            }
        }
        @Override public void onConnectionStateChange(BluetoothDevice device, int status, int state) {
            if (state == BluetoothProfile.STATE_DISCONNECTED) {
                synchronized (mtus) { mtus.remove(device.getAddress()); }
            }
        }
        @Override public void onMtuChanged(BluetoothDevice device, int mtu) {
            synchronized (mtus) { mtus.put(device.getAddress(), mtu); }
        }
        @Override public void onCharacteristicReadRequest(BluetoothDevice device, int requestId,
                int offset, BluetoothGattCharacteristic characteristic) {
            if (!characteristic.getUuid().equals(BOOTSTRAP) || offset < 0 || offset > bootstrap.length) {
                server.sendResponse(device, requestId, BluetoothGatt.GATT_INVALID_OFFSET, offset, null);
                return;
            }
            int mtu;
            synchronized (mtus) { mtu = mtus.getOrDefault(device.getAddress(), 23); }
            int end = Math.min(bootstrap.length, offset + Math.max(1, mtu - 1));
            byte[] value = Arrays.copyOfRange(bootstrap, offset, end);
            server.sendResponse(device, requestId, BluetoothGatt.GATT_SUCCESS, offset, value);
        }
    };

    private final AdvertiseCallback advertiseCallback = new AdvertiseCallback() {
        @Override public void onStartFailure(int errorCode) {
            advertising = false;
            DosendRadio.publish("E:ble_advertise:" + errorCode);
        }
    };

    synchronized void stop() {
        if (receiverRegistered) {
            try { context.unregisterReceiver(stateReceiver); } catch (IllegalArgumentException ignored) { }
            receiverRegistered = false;
            stateReceiver = null;
        }
        stopRadios();
    }

    private void stopRadios() {
        handler.removeCallbacks(beaconRotation);
        try { if (scanning && scanner != null) scanner.stopScan(scanCallback); } catch (SecurityException ignored) { }
        try { if (advertising && advertiser != null) advertiser.stopAdvertising(advertiseCallback); } catch (SecurityException ignored) { }
        for (BluetoothGatt gatt : clients.values()) closeClient(gatt);
        if (server != null) server.close();
        scanning = false;
        advertising = false;
        server = null;
        manager = null;
    }
}
