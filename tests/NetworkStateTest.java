package io.github.kongdd.easytier;

import org.json.JSONException;

public final class NetworkStateTest {
    private static String info(String fields) {
        return "{\"map\":{\"mobile\":{\"running\":true" + fields + "}}}";
    }

    private static String network(long address, int prefix) {
        return info(",\"my_node_info\":{\"virtual_ipv4\":{\"address\":{\"addr\":" + address
                + "},\"network_length\":" + prefix + "}}");
    }

    private static void reject(String json) throws Exception {
        try {
            NetworkState.read(json);
            throw new AssertionError("Unexpected valid network: " + json);
        } catch (JSONException expected) {
            // No valid route may be installed for these snapshots.
        }
    }

    public static void main(String[] args) throws Exception {
        assert NetworkState.read(info("")) == null;
        NetworkState state = NetworkState.read(network(0xc0a8ff07L, 23));
        assert state.instance.equals("mobile");
        assert state.ip.equals("192.168.255.7");
        assert state.subnet.equals("192.168.254.0");
        assert state.prefix == 23 && !state.hasPeer;
        String remote = network(0x0ac8010aL, 24).replace("\"running\":true", "\"running\":true,\"routes\":[{}]");
        assert NetworkState.read(remote).hasPeer;
        assert NetworkState.read(network(0x0ac8010aL, 32)).subnet.equals("10.200.1.10");
        reject("{}");
        reject("{\"map\":{\"mobile\":{}}}");
        reject(network(1, 0));
        reject(network(1, 33));
        reject(network(0x100000000L, 24));
    }
}
