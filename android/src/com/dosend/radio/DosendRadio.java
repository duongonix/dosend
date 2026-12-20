package com.dosend.radio;

import android.content.Context;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.LinkedBlockingDeque;

/** Small JNI facade; protocol validation and identity verification stay in Rust. */
public final class DosendRadio {
    private static final LinkedBlockingDeque<String> EVENTS = new LinkedBlockingDeque<>(64);
    private static AndroidBleRadio ble;
    private static AndroidWifiP2pRadio wifiP2p;
    private static String bootstrapJson;
    private static boolean wifiDirectAvailable;
    private static boolean wifiDirectStatusKnown;

    private DosendRadio() {}

    public static synchronized int start(Context context, String bootstrapJson, boolean visible,
            boolean bluetoothEnabled, boolean wifiDirectEnabled) {
        stop();
        EVENTS.clear();
        DosendRadio.bootstrapJson = bootstrapJson;
        wifiDirectAvailable = false;
        wifiDirectStatusKnown = false;
        Context app = context.getApplicationContext();
        ble = new AndroidBleRadio(app, withWifiDirect(bootstrapJson, false), visible);
        wifiP2p = new AndroidWifiP2pRadio(app);
        boolean bleStarted = bluetoothEnabled && ble.start();
        boolean p2pStarted = wifiDirectEnabled && wifiP2p.start(visible, true);
        if (!p2pStarted) publish("C:W:0");
        return (bleStarted ? 1 : 0) | (p2pStarted ? 2 : 0);
    }

    private static String withWifiDirect(String json, boolean enabled) {
        java.util.regex.Matcher matcher = java.util.regex.Pattern
                .compile("(\\\"capabilities\\\"\\s*:\\s*)(\\d+)").matcher(json);
        if (!matcher.find()) return json;
        int capabilities;
        try { capabilities = Integer.parseInt(matcher.group(2)) & 1; }
        catch (NumberFormatException error) { return json; }
        if (enabled) capabilities |= 2;
        return matcher.replaceFirst(java.util.regex.Matcher.quoteReplacement(matcher.group(1) + capabilities));
    }

    public static synchronized void updateBootstrap(String bootstrapJson) {
        DosendRadio.bootstrapJson = bootstrapJson;
        if (ble != null) ble.updateBootstrap(withWifiDirect(bootstrapJson, wifiDirectAvailable));
    }

    public static synchronized void setVisible(boolean visible) {
        if (ble != null) ble.setVisible(visible);
        if (wifiP2p != null) wifiP2p.setVisible(visible);
    }

    public static synchronized void connectWifiDirect(String id, String name, int tcpPort, boolean initiate) {
        if (wifiP2p != null) wifiP2p.connect(id, name, tcpPort, initiate);
    }

    public static synchronized String pollEvents() {
        List<String> batch = new ArrayList<>(16);
        EVENTS.drainTo(batch, 16);
        StringBuilder output = new StringBuilder();
        for (String event : batch) {
            if ("C:W:1".equals(event) || "C:W:0".equals(event)) {
                boolean available = "C:W:1".equals(event);
                if (!wifiDirectStatusKnown || available != wifiDirectAvailable) {
                    wifiDirectAvailable = available;
                    wifiDirectStatusKnown = true;
                    android.util.Log.i("DosendRadio", "Wi-Fi Direct discovery "
                            + (available ? "available" : "unavailable"));
                    if (ble != null && bootstrapJson != null) {
                        ble.updateBootstrap(withWifiDirect(bootstrapJson, available));
                    }
                }
                continue;
            }
            if (output.length() > 0) output.append('\n');
            output.append(event);
        }
        return output.toString();
    }

    static void publish(String event) {
        if (event != null && event.length() <= 8192) {
            if (!EVENTS.offerLast(event)) {
                EVENTS.pollFirst();
                EVENTS.offerLast(event);
            }
        }
    }

    public static synchronized void stop() {
        if (ble != null) ble.stop();
        if (wifiP2p != null) wifiP2p.stop();
        ble = null;
        wifiP2p = null;
        bootstrapJson = null;
        wifiDirectAvailable = false;
        wifiDirectStatusKnown = false;
    }
}
