package io.github.kongdd.easytier;

import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

// The VPN must be able to reconnect in the background without a password prompt.
final class SessionKey {
    private static final String STORE = "AndroidKeyStore";
    private static final String ALIAS = "mobile-session";
    private static final String CIPHER = "AES/GCM/NoPadding";
    private static final int IV_SIZE = 12;

    private static synchronized SecretKey key() throws GeneralSecurityException, IOException {
        KeyStore store = KeyStore.getInstance(STORE);
        store.load(null);
        SecretKey key = (SecretKey) store.getKey(ALIAS, null);
        if (key != null) return key;
        KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE);
        int uses = KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT;
        generator.init(new KeyGenParameterSpec.Builder(ALIAS, uses)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return generator.generateKey();
    }

    static String seal(String token) throws IOException {
        try {
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.ENCRYPT_MODE, key());
            byte[] data = cipher.doFinal(token.getBytes(StandardCharsets.US_ASCII));
            ByteBuffer bytes = ByteBuffer.allocate(IV_SIZE + data.length);
            bytes.put(cipher.getIV()).put(data);
            return Base64.encodeToString(bytes.array(), Base64.NO_WRAP);
        } catch (GeneralSecurityException error) {
            throw new IOException("无法安全保存登录凭证");
        }
    }

    static String open(String session) throws IOException {
        try {
            byte[] bytes = Base64.decode(session, Base64.NO_WRAP);
            if (bytes.length <= IV_SIZE) throw new IllegalArgumentException();
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, bytes, 0, IV_SIZE));
            byte[] token = cipher.doFinal(bytes, IV_SIZE, bytes.length - IV_SIZE);
            return new String(token, StandardCharsets.US_ASCII);
        } catch (GeneralSecurityException | IllegalArgumentException error) {
            throw new SecurityException("本机登录凭证不可用，请重新登录");
        }
    }
}
