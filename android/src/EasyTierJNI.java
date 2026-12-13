package com.easytier.jni;

// Names and signatures are part of EasyTier 2.7.1's JNI ABI.
public final class EasyTierJNI {
    static {
        System.loadLibrary("easytier_android_jni");
    }

    public static native int parseConfig(String toml);
    public static native int runNetworkInstance(String toml);
    public static native String collectNetworkInfos(int limit);
    public static native int setTunFd(String instance, int fd);
    public static native int retainNetworkInstance(String[] names);
}
