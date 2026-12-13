package io.github.kongdd.easytier;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

final class NetworkState {
    final String instance;
    final String ip;
    final String subnet;
    final int prefix;
    final boolean hasPeer;

    // EasyTier serializes IPv4 as an unsigned, big-endian integer.
    static NetworkState read(String json) throws JSONException {
        JSONObject map = new JSONObject(json).getJSONObject("map");
        if (map.length() != 1) throw new JSONException("Expected one instance");
        String name = map.keys().next();
        JSONObject info = map.getJSONObject(name);
        if (!info.optBoolean("running")) throw new JSONException("Instance stopped");
        JSONObject node = info.optJSONObject("my_node_info");
        JSONObject ipv4 = node == null ? null : node.optJSONObject("virtual_ipv4");
        if (ipv4 == null) return null; // DHCP is still negotiating.
        JSONArray routes = info.optJSONArray("routes");
        return new NetworkState(name, ipv4.getJSONObject("address").getLong("addr"),
                ipv4.getInt("network_length"), routes != null && routes.length() > 0);
    }

    private NetworkState(String name, long address, int bits, boolean peer) throws JSONException {
        if (bits < 1 || bits > 32 || address <= 0 || address > 0xffffffffL) {
            throw new JSONException("Invalid IPv4 subnet");
        }
        instance = name;
        prefix = bits;
        ip = dotted(address);
        subnet = dotted(address & (-1L << (32 - bits)));
        hasPeer = peer;
    }

    private static String dotted(long ip) {
        return (ip >> 24) + "." + ((ip >> 16) & 255) + "." + ((ip >> 8) & 255) + "." + (ip & 255);
    }
}
