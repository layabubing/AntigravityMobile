# AntigravityMobile

适配 iOS 与 Android 的手机控制电脑端 Antigravity 客户端软件。

## 目录结构

- `bridge/`：电脑端桥接服务（Rust + Axum + Tokio + WebSocket），负责连接本地 Antigravity 客户端、管理加密多账号额度查询与运行 iOS 七天自动续签调度。
- `mobile/`：跨平台手机客户端（TypeScript + React Native + Expo），适配 iOS 与 Android，支持实时查看多账号额度、浏览电脑端会话、下发任务与管理 iOS 七天续签。
- `scripts/`：Windows 开机后台常驻注册脚本、iOS 重新签名执行脚本与 AltStore / SideStore 源生成脚本。
- `.github/workflows/build-mobile.yml`：GitHub Actions 自动构建 Android `.apk`、iOS `.ipa` 并发布 `source.json`。

## 一、启动电脑端桥接服务

```powershell
cd bridge
cargo build --release
.\target\release\antigravity-mobile-bridge.exe
```

启动后控制台会输出配对页面地址（默认 `http://<局域网IP>:18790/pair`）与 AltStore / SideStore 源地址（`http://<局域网IP>:18790/ios/source.json`）。

注册为 Windows 登录后台常驻任务并放行防火墙端口：

```powershell
.\scripts\install-windows-service.ps1
```

可选环境变量：

- `ANTIGRAVITY_MOBILE_PORT`：监听端口，默认 `18790`
- `ANTIGRAVITY_MOBILE_PUBLIC_URL`：公网或 Tailscale 访问地址
- `ANTIGRAVITY_OAUTH_CLIENT_ID` / `ANTIGRAVITY_OAUTH_CLIENT_SECRET`：多账号 Google OAuth 登录凭据
- `ANTIGRAVITY_MOBILE_QUOTA_POLL_SECS`：多账号额度后台轮询间隔（秒），默认 `60`

## 二、启动与构建手机客户端

```powershell
cd mobile
npm install
npm run typecheck
npm test
npm start
```

推送 `v*` 标签（例如 `v1.0.0`）或在 GitHub Actions 手动触发 `Build Mobile Apps and Publish AltSource`，即可自动产出：

- `AntigravityMobile.apk`（Android 安装包）
- `AntigravityMobile.ipa`（iOS 未签名安装包）
- `source.json`（SideStore / AltStore 订阅源）

## 三、iOS 七天自动续签配置

完整的苹果手机构建、安装、续签与真机验收步骤见 [docs/ios-build-and-test-guide.md](docs/ios-build-and-test-guide.md)。

1. 在 iPhone 上安装 SideStore，打开手机客户端「设置」页点击「添加到 SideStore」（或直接添加 GitHub Release 中的 `source.json`），安装 `AntigravityMobile`。
2. 在 iOS「快捷指令」→「自动化」中新建每日定时自动化，关闭「运行前询问」，按顺序添加：连接 LocalDevVPN → 等待 2 秒 → SideStore「Refresh All Apps」→ 等待 30 秒 → 断开 VPN。
3. 在手机端「设置」页登记设备 UDID，开启到期前本地通知提醒；同时电脑端桥接服务会在证书满第五天自动调用 `scripts/ios-auto-resign.ps1`（`sideloader-cli` 或 `AltServer`）执行续签。
