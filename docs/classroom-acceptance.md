# 课堂网络验收

## 隔离环境验收记录

2026-12-12：课堂组网与恢复演练通过，**尚未达到正式分发条件**。服务端对应 `b376c69`，组网测试使用 0.1.1 工作区客户端，未使用安装包。生产环境只做只读核验。

| 项目 | 实测结果 |
| --- | --- |
| 环境 | macOS arm64；Lima 虚拟机 Ubuntu 26.10 arm64，8 vCPU、8 GiB，Python 3.14.8、EasyTier 2.7.1、Caddy 2.11.9。使用独立数据库，未挂载宿主目录。 |
| 回归 | Rust 97 项、Python 55 项通过。Clippy、格式、Windows GNU 交叉检查和 macOS 安装前置脚本测试通过。 |
| 真实组网 | 分别运行集中网关 40 人、TUN/TCP、P2P 40 人三组测试。大班 40 个学生 Core，另一班 2 个，两班各 1 个教师。验证地址唯一、教师固定地址、同课互通、跨课隔离、重连及关课后旧凭据不能经网关重入。 |
| 直连与回退 | 40 个学生与教师均有双向直连路由并通过 TCP 探测。阻断其中一名学生的直连后，该学生经网关中继仍可通信。Rust 受管客户端另测关课后师生 Core 自动停止、RPC 端口关闭。 |
| 版本回退 | 使用上次部署备份中的课堂 API 代码和全新测试数据。当前版建密码课，重启后旧会话失效；回退后旧令牌仍可管理课程，其他教师无权访问；再升级后密码登录、课程和凭据均有效。 |
| 数据恢复 | 停止测试服务，用 SQLite 备份接口复制网关、用户和课程密码库并检查完整性，配套保留测试密钥。关课并改密后，从备份恢复到新目录，验证原管理员及教师密码、旧令牌、课程归属、课程密码和原网络凭据。 |
| HTTPS | 测试 CA 和真实 Caddy、systemd 验证部署脚本远端逻辑：替换证书后核对虚拟机内 TLS 握手返回的证书，错配私钥被拒绝，注入启动失败后恢复上一个证书。未触发生产签发或替换生产证书。 |
| 生产只读核验 | 5 个服务运行正常，后台静态文件与本地相同，未认证管理及课程接口返回 401，随机有效格式的课程号查询状态返回 200 且未激活，TCP 22020 可达。待设置密码的教师为 0。续签定时器上次检查成功，签发机与公网证书序列号和有效期一致，到期时间为 2027-03-08 04:23:29 UTC。 |

演练修复：脚本统一使用 LF，避免开启 Git 自动换行转换后执行失败；证书切换使用 Python 3 的 `os.replace`，避免部分 `mv -T` 实现将旧链接误判为目录。修复已在隔离环境验证，未部署到生产。

仍需验证实际 DNS-01 续签与公网部署，核验 Windows 0.1.1 安装包，并用不同网络的全新系统实测入课、通信、RustDesk 协助和关课。虚拟机内的独立 Core 不能替代这些验收。

### macOS 成品核验

- **0.1.1 工作区（Apple Silicon 验收版）**：`/mnt/o/Web/EasyTier-UI-0.1.1-acceptance-arm64-no-rustdesk.dmg`（18.15 MB），SHA-256：`ee253c34b9127b1693c6e2385b61db15afe0184a3069142dc8874c788ac2b225`。应用和镜像均经 `KongDD Code Signing` 自签，严格签名验证、指纹核对、镜像校验和副本比对均通过，未经 Apple 公证。
- 只读挂载副本复核：应用签名验证通过，`classroom-api.txt` 指向 `https://ecohydro.top:8443`，无额外凭据文件或个人组网配置。未捆绑 RustDesk，远程协助需另行安装。未验收全新系统上的安装和跨网连接。

### Windows 成品核验

- **0.1.0（`965ccbb`，仅作旧版基线）**：GitHub Actions 产物 `16260086289` 中的安装包与 GitHub Release 下载件逐字节一致，SHA-256 为 `b31ee34e4807704e5417d856e5c3755bc3ba443396b648ff72323a8f22f3ff6c`。静态解包核对 10 个文件和卸载程序记录；7 个 EasyTier 文件与官方 2.7.1 归档一致，RustDesk 1.5.4 MSI 哈希匹配，`classroom-api.txt` 指向 `https://ecohydro.top:8443`。未发现额外配置文件或已检查的明文凭据标记。
- **0.1.1 工作区**：已生成离线构建交接 ZIP，**不是正式安装包**。未包含 RustDesk MSI，解包后清单中的 11 个文件均通过 SHA-256 校验。
  - 交接包：`dist/EasyTier-UI-0.1.1-win-x64-offline-inputs-no-rustdesk.zip`（49.21 MB），SHA-256：`22ca500809e3d3652ea1f87cd9145d985320d66bc90ebca9b25beae6cf89afdf`。
  - 包内主程序：`payload/easytier-ui.exe`（`x86_64-pc-windows-gnu` Release，已重映射构建路径并剥离符号），SHA-256：`97ac7dc165ea3b30ff97b1923fb38d52111cda410effb89659df30f4dd59afc4`。
  - 运行 `48945966282` 在版本检查阶段停止。仍需在获授权的隔离 Windows x64 环境中使用 Inno Setup 6.5.4 生成安装包，再完成成品静态核验和 Windows 实机验收。

## 网段

新建课程从 `10.200.0.0/16` 分配独立 `/24`，由 EasyTier Web 的 `virtual_cidr` 持久化；检查专用账号的所有已配置网段，避免重叠。教师使用该网段的 `.1`，学生使用 EasyTier DHCP。旧课没有 `virtual_cidr` 时保留原有 DHCP，不在线迁移。升级服务端和客户端后再创建新课。

单个课堂服务进程的创建操作由现有锁串行化；不要同时通过多个服务进程或外部管理工具创建/修改网段。该地址池仍可能与终端本地网络重叠，部署前检查。DHCP 是分布式的，教师尚未上线时学生可能短暂获得 `.1`，教师加入后应收敛至唯一地址；这必须经真实网关测试验证。固定教师地址只支持每门课一个教师节点。新课程启用 P2P 优先：教师主动直连，学生按需直连，失败时保留网关中继。客户端每 10 秒检查课程状态；关课或 30 秒未验证状态时断开本机 Core。旧服务或旧课程没有 P2P 能力标记时保留集中中继。服务端与 Caddy 的 `/status` 路由必须一起部署。课程状态仅返回是否有效，不返回凭据。此检查约束受管理客户端，不保证恶意修改的 Core 遵守关课；关闭课程可阻止旧凭据经原网关重新加入，但不能保证已经交换凭据的第三方 Core 无法自行直连。

## 自动验收

```sh
python3 -m unittest discover -s tests -p 'classroom_*.py' -v
cargo test --workspace --features gui
```

真实网关联调必须安装 EasyTier 2.7.1 的 `easytier-core`、`easytier-cli`，使用升级后的独立测试课堂服务及教师令牌。脚本会创建并关闭测试课程，请勿使用生产课堂进行压力测试。

```sh
python3 tests/classroom_live.py https://test.example.com:8443 /path/to/test-token
python3 tests/classroom_live.py https://test.example.com:8443 /path/to/test-token --protected --students 40
```

默认测试两门课程，其中 B 总是有密码，`--protected` 使两门均有密码。`--students 40` 在 A 启动 40 个学生节点。检查学生先上线、教师上线后的 DHCP 收敛、不同课程 IP 与路由隔离、退出重连、关课、旧课程号和旧凭据失效、其他课程不受影响。CLI 失败不会当作成功断网；TCP 隔离要求明确的连接失败，不能以命名空间或探测程序异常代替，并在隔离探测前后检查同课 TCP 正常。双密码测试还交叉验证两门课的密码不能互用。压力测试保持 40 个真实学生进程同时在线；限制观测 CLI 并发至 4 个及其 Tokio worker 数为 1，避免 CI 观测开销干扰组网。本机回环网关不绑定物理网卡，公网网关保持默认行为。40 节点 DHCP 收敛等检查最多等待 180 秒，仍要求全员一致、IP 唯一；超时打印每个节点的 RPC 状态、虚拟地址和缺失节点，不打印凭据。

真实 TCP 数据面测试只在一次性 Linux 测试机上以 root 执行，先把测试 EasyTier Web 网关的 `--gateway-peer-url` 设为 `tcp://172.31.250.1:22020`，其 Web API 和课堂 API 仍为本机回环地址。确认 `172.31.250.0/24` 没有被宿主机占用。脚本建立临时网桥及独立网络命名空间，退出后清理：

```sh
sudo env "PATH=$PATH" python3 tests/classroom_live.py http://127.0.0.1:17452 /path/to/test-token --tun
```

`Classroom acceptance` 工作流在 GitHub Actions 上使用固定版本 EasyTier 与独立临时数据库执行 API、真实网关、40 节点和 Linux TUN/TCP 检查。P2P 作业额外要求 40 名学生与教师的双向直连路由、真实 TCP，以及阻断直连后的中继与 TCP 连通。集中网关压力作业随后通过生产 Rust 客户端的 API、配置、租约与 Connection 启动实际教师和学生 Core，确认双方在线后由服务端关课，验证租约驱动 Core 停止及 RPC 端口关闭（无需 TUN）；不以测试脚本主动终止进程替代这一检查。原有 CI 继续验证 macOS、Windows Rust 测试与安装包。只有所有检查均通过后才进入手动验收；Linux TUN 测试不能代替 macOS/Windows 实机网卡与 RustDesk 操作测试。
