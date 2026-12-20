package com.dosend.radio;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.net.wifi.p2p.WifiP2pConfig;
import android.net.wifi.p2p.WifiP2pDevice;
import android.net.wifi.p2p.WifiP2pDeviceList;
import android.net.wifi.p2p.WifiP2pInfo;
import android.net.wifi.p2p.WifiP2pManager;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import java.net.InetAddress;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/** Native WifiP2pManager lifecycle. Actual endpoint verification remains in Rust/TLS. */
final class AndroidWifiP2pRadio {
    private static final long DISCOVERY_INTERVAL_MS = 30_000L;
    private final Context context;
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final Map<String, Request> requests = new HashMap<>();
    private WifiP2pManager manager;
    private WifiP2pManager.Channel channel;
    private List<WifiP2pDevice> peers = new ArrayList<>();
    private BroadcastReceiver receiver;
    private String connectingId;
    private boolean started;
    private boolean visible;
    private final Runnable connectionTimeout = () -> {
        synchronized (AndroidWifiP2pRadio.this) {
            if (connectingId == null || !started) return;
            connectingId = null;
            try { if (manager != null && channel != null) manager.cancelConnect(channel, null); }
            catch (SecurityException ignored) { }
            DosendRadio.publish("E:wifi_direct:timeout");
            requestPeers();
        }
    };

    AndroidWifiP2pRadio(Context context) { this.context = context; }

    synchronized boolean start(boolean visible, boolean enabled) {
        if (!enabled) return false;
        this.visible = visible;
        if (!context.getPackageManager().hasSystemFeature("android.hardware.wifi.direct")) return false;
        manager = (WifiP2pManager) context.getSystemService(Context.WIFI_P2P_SERVICE);
        if (manager == null) return false;
        channel = manager.initialize(context, Looper.getMainLooper(), () -> {
            synchronized (AndroidWifiP2pRadio.this) {
                channel = manager.initialize(context, Looper.getMainLooper(), null);
                beginDiscovery();
            }
        });
        if (channel == null) return false;
        IntentFilter filter = new IntentFilter();
        filter.addAction(WifiP2pManager.WIFI_P2P_STATE_CHANGED_ACTION);
        filter.addAction(WifiP2pManager.WIFI_P2P_PEERS_CHANGED_ACTION);
        filter.addAction(WifiP2pManager.WIFI_P2P_CONNECTION_CHANGED_ACTION);
        receiver = new BroadcastReceiver() {
            @Override public void onReceive(Context ignored, Intent intent) {
                String action = intent.getAction();
                if (WifiP2pManager.WIFI_P2P_STATE_CHANGED_ACTION.equals(action)) {
                    int state = intent.getIntExtra(WifiP2pManager.EXTRA_WIFI_STATE, -1);
                    if (state == WifiP2pManager.WIFI_P2P_STATE_ENABLED) beginDiscovery();
                    else {
                        DosendRadio.publish("C:W:0");
                        DosendRadio.publish("E:wifi_direct:disabled");
                    }
                } else if (WifiP2pManager.WIFI_P2P_PEERS_CHANGED_ACTION.equals(action)) {
                    requestPeers();
                } else if (WifiP2pManager.WIFI_P2P_CONNECTION_CHANGED_ACTION.equals(action)) {
                    requestConnectionInfo();
                }
            }
        };
        try {
            if (Build.VERSION.SDK_INT >= 33) context.registerReceiver(receiver, filter, Context.RECEIVER_EXPORTED);
            else context.registerReceiver(receiver, filter);
        } catch (SecurityException error) {
            receiver = null;
            return false;
        }
        started = true;
        beginDiscovery();
        if (visible) handler.postDelayed(discoveryLoop, DISCOVERY_INTERVAL_MS);
        return true;
    }

    synchronized void connect(String id, String name, int tcpPort, boolean initiate) {
        if (!started || id == null || name == null || tcpPort <= 0 || tcpPort > 65535) return;
        if (requests.size() >= 32 && !requests.containsKey(id)) return;
        requests.put(id, new Request(id, name, tcpPort, initiate));
        requestPeers();
    }

    synchronized void setVisible(boolean next) {
        if (visible == next || !started) return;
        visible = next;
        handler.removeCallbacks(discoveryLoop);
        if (visible) {
            beginDiscovery();
            handler.postDelayed(discoveryLoop, DISCOVERY_INTERVAL_MS);
        } else {
            try {
                if (manager != null && channel != null) manager.stopPeerDiscovery(channel, null);
            } catch (SecurityException ignored) { }
        }
    }

    private final Runnable discoveryLoop = new Runnable() {
        @Override public void run() {
            synchronized (AndroidWifiP2pRadio.this) {
                if (!started) return;
                beginDiscovery();
                handler.postDelayed(this, DISCOVERY_INTERVAL_MS);
            }
        }
    };

    private void beginDiscovery() {
        if (!visible || manager == null || channel == null) return;
        try {
            manager.discoverPeers(channel, new WifiP2pManager.ActionListener() {
                @Override public void onSuccess() { DosendRadio.publish("C:W:1"); }
                @Override public void onFailure(int reason) {
                    DosendRadio.publish("C:W:0");
                    DosendRadio.publish("E:wifi_direct_discovery:" + reason);
                }
            });
        } catch (SecurityException error) {
            DosendRadio.publish("C:W:0");
            DosendRadio.publish("E:wifi_direct:permission");
        }
    }

    private void requestPeers() {
        if (manager == null || channel == null) return;
        try {
            manager.requestPeers(channel, (WifiP2pDeviceList list) -> {
                synchronized (AndroidWifiP2pRadio.this) {
                    peers = new ArrayList<>(list.getDeviceList());
                    connectBestPeer();
                }
            });
        } catch (SecurityException error) {
            DosendRadio.publish("E:wifi_direct:permission");
        }
    }

    private void connectBestPeer() {
        if (connectingId != null || requests.isEmpty() || peers.isEmpty()) return;
        Request request = null;
        WifiP2pDevice target = null;
        for (WifiP2pDevice peer : peers) {
            for (Request candidate : requests.values()) {
                if (!candidate.initiate) continue;
                if (peer.deviceName != null && peer.deviceName.equalsIgnoreCase(candidate.name)) {
                    if (request != null) return;
                    request = candidate;
                    target = peer;
                }
            }
        }
        List<Request> initiators = new ArrayList<>();
        for (Request candidate : requests.values()) if (candidate.initiate) initiators.add(candidate);
        if (request == null && initiators.size() == 1 && peers.size() == 1) {
            request = initiators.get(0);
            target = peers.get(0);
        }
        if (request == null || target == null) return;
        WifiP2pConfig config = new WifiP2pConfig();
        config.deviceAddress = target.deviceAddress;
        config.groupOwnerIntent = 0;
        connectingId = request.id;
        handler.removeCallbacks(connectionTimeout);
        handler.postDelayed(connectionTimeout, 60_000L);
        try {
            manager.connect(channel, config, new WifiP2pManager.ActionListener() {
                @Override public void onSuccess() { }
                @Override public void onFailure(int reason) {
                    synchronized (AndroidWifiP2pRadio.this) {
                        connectingId = null;
                        handler.removeCallbacks(connectionTimeout);
                        DosendRadio.publish("E:wifi_direct_connect:" + reason);
                        handler.postDelayed(() -> requestPeers(), 5_000L);
                    }
                }
            });
        } catch (SecurityException error) {
            connectingId = null;
            DosendRadio.publish("E:wifi_direct:permission");
        }
    }

    private void requestConnectionInfo() {
        if (manager == null || channel == null) return;
        try {
            manager.requestConnectionInfo(channel, (WifiP2pInfo info) -> {
                synchronized (AndroidWifiP2pRadio.this) {
                    if (info == null || !info.groupFormed) {
                        connectingId = null;
                        handler.removeCallbacks(connectionTimeout);
                        return;
                    }
                    handler.removeCallbacks(connectionTimeout);
                    Request request = requests.get(connectingId);
                    if (request == null && requests.size() == 1) request = requests.values().iterator().next();
                    if (request != null && !info.isGroupOwner) {
                        InetAddress owner = info.groupOwnerAddress;
                        if (owner != null && !owner.isAnyLocalAddress()) {
                            DosendRadio.publish("R:" + request.id + "|" + owner.getHostAddress()
                                    + "|" + request.tcpPort);
                        }
                    }
                    DosendRadio.publish("S:wifi_direct:connected");
                }
            });
        } catch (SecurityException error) {
            DosendRadio.publish("E:wifi_direct:permission");
        }
    }

    synchronized void stop() {
        if (!started) return;
        started = false;
        handler.removeCallbacks(discoveryLoop);
        handler.removeCallbacks(connectionTimeout);
        try { if (receiver != null) context.unregisterReceiver(receiver); } catch (IllegalArgumentException ignored) { }
        try {
            if (manager != null && channel != null) {
                manager.stopPeerDiscovery(channel, null);
                manager.removeGroup(channel, null);
            }
        } catch (SecurityException ignored) { }
        receiver = null;
        channel = null;
        manager = null;
        connectingId = null;
        peers.clear();
        requests.clear();
    }

    private static final class Request {
        final String id;
        final String name;
        final int tcpPort;
        final boolean initiate;
        Request(String id, String name, int tcpPort, boolean initiate) {
            this.id = id;
            this.name = name.toLowerCase(Locale.ROOT);
            this.tcpPort = tcpPort;
            this.initiate = initiate;
        }
    }
}
