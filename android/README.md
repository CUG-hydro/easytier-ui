# EasyTier UI · Android

适用于 Android 8.0 及以上的 ARM64 手机，无需 root。Rust 负责账号认证、配置生成和 EasyTier 2.7.1 组网；Android 原生界面负责交互、VPN 授权和前台服务。仅接管虚拟 IPv4 网段。

## 登录与连接

1. 安装 `EasyTier-UI-0.1.0-arm64.apk`，允许通知。用[已有教师账号](../docs/classroom.md#课堂用户管理)的工号和密码登录。没有默认密码，不使用桌面本机密码或网页后台管理员密码。
2. 若服务端已为该工号授权[管理网络](#管理网络授权)，登录后默认连接它，无需建课。已登录但没有组网的手机重新打开应用即可刷新。未授权时仍只列出该账号的课堂组网，一个自动连接，多个点选。手机使用 DHCP，首次连接需确认 Android VPN 授权。
3. 不再支持本机新建或导入 TOML。升级前请自行保留原配置文件，首次打开新版会清除旧版本机配置。服务地址默认为 `https://ecohydro.top:8443`，自建服务可在构建 APK 前设置 `EASYTIER_MOBILE_API`，非本机地址必须使用 HTTPS。

升级服务端 `server/classroom.py` 和 `server/users.py` 并重启课堂 API 后，在手机上登录一次即可长期使用。旧服务端仍只签发 8 小时会话；已签发的临时会话不会自动升级。应用通过 Android Keystore 加密保存设备凭证，不保存密码或组网密钥。

「断开」只停止 VPN，组网关闭后可另选组网。「退出登录」清除本地凭证并请求服务端注销，其他设备不受影响。离线退出时无法通知服务端。设备丢失时，管理员可在新版后台「更多操作 → 手机登录」注销对应凭证；无法确定记录时请重置密码或禁用账号。联网时每分钟复核权限，明确拒绝时断开；服务连续不可达约 3 分钟后停止转发并重试。

## 管理网络授权

仅对使用共享密钥、TCP 节点和私有 IPv4 `/24` 网段的管理网络启用。课堂 API 服务设置 `CLASSROOM_MANAGEMENT_FILE` 指向服务账号独占的 JSON 文件（权限 `0600`），重启 API 生效。未设置时不授权任何账号。不要把文件放到下载目录、仓库或 APK 中。

文件只包含五个字符串字段：`teacher_number` 为获授权的教师工号（保留前导零），`network` 和 `key` 分别取自桌面配置的 `network_identity.network_name` 和 `network_identity.network_secret`，`relay` 取 `peer` 的 TCP 地址，`cidr` 为桌面虚拟 IP 所在的网络地址，如 `10.44.77.0/24`。不上传整份桌面配置、实例 ID 和固定 IP。

`GET /courses` 只返回授权标记和课程号。连接时，指定工号的有效手机凭证才可通过 HTTPS `POST /teach` 请求 `management`，服务端重新核验权限，返回组网参数，不返回工号。手机在内存中生成配置。移除授权后重启 API，手机下次复核时断开。**共享密钥一旦泄露，注销凭证不能收回已复制的密钥，须在所有节点轮换密钥。**

## 设备与网速

首页电源键只连接或断开本机 VPN，不会关闭组网。断开后可点组网编号切换网络。右上角齿轮提供后台设置、系统 VPN 设置和退出登录。

首页显示本机虚拟 IP、连接时长和可达的对端设备。绿色「P2P 直连」表示已有直连隧道，橙色「中继」表示需经其他节点转发。延迟来自核心的链路或路径估计。前台每 2 秒采样一次，上传和下载按本机隧道字节增量计算，含协议开销，并非带宽测速。中继流量已计入直连的下一跳，无法单独归属时显示「—」，不重复累加。离开首页后停止界面采样。

## 手机远程控制电脑

手机安装[官方 RustDesk](https://rustdesk.com/download)，电脑在 RustDesk「设置 → 安全」中开启「直接 IP 访问」，使用默认端口 TCP 21118，仅允许可信组网访问。双方连入同一网络后，点电脑设备卡片上的「远程」，由 RustDesk 连接电脑的虚拟 IP 并完成认证。无需输入 RustDesk ID，EasyTier 不接收远控密码。手机未安装时可选择官网下载或复制 IP。

只有当前 VPN 网段中地址唯一的私有 IPv4 对端显示按钮，直连和中继均可。按钮不表示对端已运行 RustDesk。Android 14 模拟器与官方 RustDesk 1.5.3 已验证到 Mac 密码提示，未输入密码或控制桌面。

## 后台运行

将电池用量设为「不受限制」，部分手机还需允许自启动。开机恢复需在系统 VPN 设置中开启「始终开启 VPN」，不要开启「阻止未使用 VPN 的连接」。系统重建服务时会凭有效会话重新获取配置；异常按 2、4、8 秒递增重试，最长间隔 60 秒。手动断开或撤销授权后不自动恢复。系统强行停止和厂商省电限制可能阻止恢复。

「等待对端」只表示虚拟网卡已建立。验收时请从另一台组网设备访问手机虚拟 IP；分别测试锁屏、切换 Wi-Fi/移动数据、重启及手动断开。发现远端路由不等于业务可达。

## 构建

Android 版本名固定为 `0.1.0`，不随功能更新递增。保留 `versionCode=5`，兼容已安装的测试版。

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
