package io.github.kongdd.easytier;

import java.io.IOException;

final class NetworkApi {
    static {
        System.loadLibrary("easytier_ui");
    }

    private static native String request(String operation, String value, String argument) throws IOException;

    static String login(String user, String password) throws IOException {
        String token = request("login", user, password);
        try {
            return SessionKey.seal(token);
        } catch (IOException error) {
            revoke(token);
            throw error;
        }
    }

    static String[] networks(String session) throws IOException {
        String ids = request("list", SessionKey.open(session), "");
        return ids.isEmpty() ? new String[0] : ids.split("\n");
    }

    static String profile(String session, String code) throws IOException {
        return request("profile", SessionKey.open(session), code);
    }

    static void check(String session, String code) throws IOException {
        request("check", SessionKey.open(session), code);
    }

    static void logout(String session) {
        try {
            revoke(SessionKey.open(session));
        } catch (IOException | SecurityException ignored) {
            // Local sign-out does not depend on access to the device key.
        }
    }

    private static void revoke(String token) {
        try {
            request("logout", token, "");
        } catch (IOException | SecurityException ignored) {
            // A password reset also revokes credentials from offline devices.
        }
    }
}
