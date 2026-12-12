- 遵循Linux极简主义，函数化编程思维，一次做好一件事，不要写超长的函数
- 业务规则不要写在 UI 里。界面负责显示和交互；具体规则写成独立函数，不打开界面也能测试。
- 代码质量有要求，我会逐行审阅每一行代码，要符合一个资深程序员的审美
- 检查代码修改影响时，使用 `codebase-memory-mcp` 分析调用关系和影响范围
- 测试放到tests文件夹，功能改完并通过测试后，关闭旧版，运行新版

## macOS 签名与分发

- 本地仅使用 `KongDD Code Signing`（`SIGN_IDENTITY=889212A448F34BC42B2424035BB9485DE4942F52`），弃用 `Mac Helper Local Signing` 和 `K380 Local Code Signing`。
- 签名前用 `security find-identity -v -p codesigning` 核对指纹；不可用时停止并告知用户，不换证或使用临时签名。
- `.pkg` 另需 Installer 证书，不能使用应用自签证书代替。
- 制作 macOS 安装包时，`.app` 和 `.dmg` 均用 `KongDD Code Signing` 自签。无需 Apple Developer ID、公证或再次确认；其他 Mac 首次打开时可能收到安全提示。
- 用 `codesign --verify --strict` 分别验证 `.app` 和 `.dmg`，核对两者实际签名证书的 SHA-1 指纹均与 `SIGN_IDENTITY` 一致，再用 `hdiutil verify` 校验镜像。
- **安装包存放目录：`/mnt/o/Web/`**。校验通过后立即将 `.dmg` 复制到该目录，用 `cmp` 核对副本并报告完整路径。校验失败或目录不可用时停止并报错。
