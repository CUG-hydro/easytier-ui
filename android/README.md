# EasyTier UI · Android

适用于 Android 8.0 及以上的 ARM64 手机，无需 root。Rust 负责账号认证、配置生成和 EasyTier 2.7.1 组网；Android 原生界面负责交互、VPN 授权和前台服务。仅接管虚拟 IPv4 网段。

## 登录与连接

1. 安装 `EasyTier-UI-0.1.4-arm64.apk`，允许通知。用[已有教师账号](../docs/classroom.md#课堂用户管理)的工号和密码登录。没有默认密码，不使用桌面本机密码或网页后台管理员密码。
2. 服务端只返回该账号名下的组网。一个组网自动连接，多个组网点选；没有组网时需先用该账号在桌面端建课，再点「选择组网」。手机使用 DHCP，不占用教师电脑的固定地址。首次连接需确认 Android VPN 授权。
3. 不再支持本机新建或导入 TOML。升级前请自行保留原配置文件，首次打开新版会清除旧版本机配置。服务地址默认为 `https://ecohydro.top:8443`，自建服务可在构建 APK 前设置 `EASYTIER_MOBILE_API`，非本机地址必须使用 HTTPS。

升级服务端 `server/classroom.py` 和 `server/users.py` 并重启课堂 API 后，在手机上登录一次即可长期使用。旧服务端仍只签发 8 小时会话；已签发的临时会话不会自动升级。应用通过 Android Keystore 加密保存设备凭证，不保存密码或组网密钥。

「断开」只停止 VPN，组网关闭后可另选组网。「退出登录」清除本地凭证并请求服务端注销，其他设备不受影响。离线退出时无法通知服务端，设备丢失请立即重置密码或禁用账号。联网时每分钟复核权限，明确拒绝时断开；服务连续不可达约 3 分钟后停止转发并重试。

## 后台运行

将电池用量设为「不受限制」，部分手机还需允许自启动。开机恢复需在系统 VPN 设置中开启「始终开启 VPN」，不要开启「阻止未使用 VPN 的连接」。系统重建服务时会凭有效会话重新获取配置；异常按 2、4、8 秒递增重试，最长间隔 60 秒。手动断开或撤销授权后不自动恢复。系统强行停止和厂商省电限制可能阻止恢复。

「等待对端」只表示虚拟网卡已建立。验收时请从另一台组网设备访问手机虚拟 IP；分别测试锁屏、切换 Wi-Fi/移动数据、重启及手动断开。发现远端路由不等于业务可达。

## 构建

需要 JDK 17+、Android SDK 35、Build Tools 35.0.0、NDK r28c、Rust stable、protoc、CMake、zip。设置 `ANDROID_HOME`、`ANDROID_NDK_HOME`，将 `KEYSTORE` 指向独立的 Android 签名密钥库（绝对路径、单个别名），通过环境变量 `KEYSTORE_PASSWORD` 提供密码。升级须沿用原签名，密钥不要提交到仓库。

```sh
rustup target add aarch64-linux-android --toolchain stable
export PATH="$(rustup run stable rustc --print sysroot)/bin:$PATH"
android/build-core.sh
android/build-apk.sh
```

首次构建校验并解压 [EasyTier v2.7.1 源码](https://github.com/EasyTier/EasyTier/tree/v2.7.1)，按其 `Cargo.lock` 编译未修改的 JNI 动态库（LGPL-3.0）。只改 Java 时重跑第二个脚本即可。产物在 `dist/`，不含个人配置或签名私钥。

共享客户端和配置用 Rust 测试，路由测试需 `org.json:json:20250517` 的 JAR：

```sh
cargo test --lib --features mobile
mkdir -p dist/android/tests
javac -cp "$JSON_JAR" -d dist/android/tests android/src/NetworkState.java tests/NetworkStateTest.java
java -ea -cp "$JSON_JAR:dist/android/tests" io.github.kongdd.easytier.NetworkStateTest
```
