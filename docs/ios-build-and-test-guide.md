# 苹果手机（iOS）构建与测试指南

## 一、前置环境准备

### 1. 电脑端基础工具与 Antigravity 检查（Windows）

在 PowerShell 中依次确认以下环境就绪：

1. **Rust 编译环境**：确认已安装 `rustc` 与 `cargo`（1.80 及以上版本），用于编译电脑端桥接服务 `bridge/`：

```powershell
rustc --version
cargo --version
```

2. **Node.js 与 npm**：确认已安装 Node.js 22 及以上版本，用于运行手机端类型检查、单元测试、Expo 预览与 `source.json` 生成脚本：

```powershell
node --version
npm --version
```

3. **Git 与远程仓库权限**：确认本地已关联 GitHub 仓库，便于推送标签触发云端 macOS 构建 iOS 安装包：

```powershell
git --version
git remote -v
```

4. **桌面版 Antigravity 客户端运行状态**：启动电脑端 Antigravity 客户端并完成登录，确认本地数据目录中已生成活跃实例文件与 `agentapi.bat`：

```powershell
Get-ChildItem "$env:USERPROFILE\.gemini\antigravity\daemon\hub_*.json"
Test-Path "$env:USERPROFILE\.gemini\antigravity\bin\agentapi.bat"
```

### 2. Windows 苹果设备驱动准备（无需安装官方完整版 iTunes 与 iCloud）

Windows 系统与 iPhone 进行 USB 通信仅需苹果底层设备驱动（`Apple Mobile Device Support`），无需安装完整的官方 iTunes 与 iCloud 桌面程序：

1. **使用爱思助手一键补齐驱动**：安装并打开爱思助手，首次运行或进入「工具箱 → 安装/修复 iTunes 驱动」点击一键安装苹果底层设备驱动。
2. **建立电脑与 iPhone 信任关系**：使用支持数据传输的 USB 数据线将 iPhone 连接到电脑，在手机弹出的「信任此电脑」提示中点击**信任**并输入锁屏密码。
3. **记录设备 UDID**：在爱思助手首页确认设备已成功识别，点击复制并保存设备的 **UDID**（后续在手机客户端「iOS 七天自动续签中心」登记设备与电脑端自动重新签名时需要用到）。
4. **明确工具分工**：
   - 使用爱思助手内置的「工具箱 → IPA 签名」可直接用个人 Apple ID 签名并安装 `AntigravityMobile.ipa` 到 iPhone（适合快速验证真机功能，满七天后需再次连接电脑使用爱思助手重新签名）。
   - 如需实现手机端脱离电脑自动每七天续签，可保留爱思助手装好的底层驱动，配合 SideStore 官方轻量工具 **`iLoader`**（自动使用远程 Anisette 服务器，无需安装官方 iCloud）一次性完成 SideStore 安装与设备配对文件导入。

### 3. 网络与防火墙准备

1. **局域网连通条件**：
   - 电脑与 iPhone 连接至同一无线局域网（确保路由器后台未开启「AP 隔离」或「客户端隔离」）。
   - 在电脑 PowerShell 执行 `ipconfig`，记录当前无线网卡或有线网卡的 IPv4 地址（例如 `192.168.1.10`）。建议在路由器管理后台为该电脑绑定静态局域网 IP，防止电脑重启后地址变动。
2. **远程公网访问条件（外出使用蜂窝网络控制电脑时配置）**：
   - 在电脑与 iPhone 上分别安装并登录同一个 Tailscale 账号，获取电脑的 Tailscale 内网地址（例如 `100.64.0.10`）。
   - 启动桥接服务前设置环境变量 `ANTIGRAVITY_MOBILE_PUBLIC_URL=http://100.64.0.10:18790`。
3. **防火墙放行准备**：
   - 电脑端桥接服务默认监听 TCP `18790` 端口。后续运行 `.\scripts\install-windows-service.ps1` 时使用管理员权限打开 PowerShell，脚本会自动添加入站放行规则。

### 4. 苹果手机端（iPhone）准备

1. **确认系统版本**：打开 iPhone「设置 → 通用 → 关于本机」，确认 iOS 版本为 **16.0 及以上**。
2. **开启开发者模式**：首次通过爱思助手或 SideStore 安装侧载应用后，进入「设置 → 隐私与安全性 → 开发者模式」打开开关，按系统提示重启手机并在重启后输入锁屏密码确认启用。
3. **核对 Apple ID 签名名额**：
   - 免费个人 Apple ID 的开发证书有效期为七天，单台设备同时最多激活 **3 个** 侧载应用（SideStore 占用 1 个名额，`AntigravityMobile` 占用 1 个名额），且每七天最多新注册 10 个 App ID。
   - 确认所用 Apple ID 已开启双重认证且可正常登录。
4. **预先安装本地回环 VPN 应用**：在 iPhone 的 App Store 免费下载 **LocalDevVPN**（或 **StosVPN**），用于 SideStore 在手机本地刷新七天签名。

### 5. 多账号额度监控凭据准备

- 准备需要同时监控剩余额度的多个 Google / Antigravity 账号。
- 若计划在手机端通过 Google OAuth 网页授权新增账号，启动桥接服务前在电脑端配置环境变量 `ANTIGRAVITY_OAUTH_CLIENT_ID` 与 `ANTIGRAVITY_OAUTH_CLIENT_SECRET`；若计划直接导入已有刷新令牌，提前准备好各个账号对应的 `refresh_token`。

---

## 二、启动并检查电脑端桥接服务

在项目根目录执行编译与启动：

```powershell
cd bridge
cargo build --release
.\target\release\antigravity-mobile-bridge.exe
```

放行 Windows 防火墙 TCP `18790` 端口并注册开机后台常驻任务：

```powershell
.\scripts\install-windows-service.ps1
```

在电脑浏览器访问以下三个地址确认服务正常运行：

- `http://127.0.0.1:18790/ping`：返回包含 `"status": "ok"` 的 JSON。
- `http://<电脑局域网IP>:18790/pair`：页面正常渲染配对二维码。
- `http://<电脑局域网IP>:18790/ios/source.json`：返回合法的 SideStore / AltStore 源描述 JSON。

---

## 三、构建 iOS 安装包（`.ipa`）

```mermaid
flowchart LR
    Code["推送代码或创建标签 v*"] --> CI["GitHub Actions (macos-15)\nexpo prebuild + pod install + xcodebuild"]
    CI --> Release["GitHub Release\nAntigravityMobile.ipa + source.json"]
    Release --> SideStore["iPhone SideStore 添加源并安装"]
    SideStore --> Shortcut["iOS 快捷指令每日自动刷新"]
    Release --> LocalBridge["可选：放入 bridge/data/AntigravityMobile.ipa\n电脑端第五天自动重新签名"]
```

### 方式 A：GitHub Actions 云端自动构建（适用于 Windows 电脑）

1. 推送版本标签触发自动构建与发布：

```powershell
git tag v1.0.0
git push origin v1.0.0
```

   或在 GitHub 仓库页面进入 **Actions → Build Mobile Apps and Publish AltSource → Run workflow**，输入版本号（例如 `1.0.0`）手动启动。

2. 等待以下任务完成：
   - `build-ios-ipa`：在 `macos-15` 环境执行 `npx expo prebuild --platform ios --non-interactive`、`pod install` 与无签名 `xcodebuild`，生成 `AntigravityMobile.ipa`。
   - `publish-release`：生成包含精确安装包体积与下载地址的 `source.json`，并自动发布到 GitHub Releases。

3. 在 GitHub Releases 页面确认产出包含 `AntigravityMobile.ipa` 与 `source.json`。
4. 如需电脑端局域网分发与第五天自动重新签名，将下载好的 `AntigravityMobile.ipa` 复制到电脑的 `bridge/data/AntigravityMobile.ipa`。

### 方式 B：本地 macOS 使用 Xcode 构建与真机运行

在 macOS 终端进入 `mobile/` 目录执行：

```bash
cd mobile
npm ci
npx expo prebuild --platform ios --non-interactive
cd ios
pod install
open *.xcworkspace
```

在 Xcode 中完成以下操作：

1. 选中主 Target → **Signing & Capabilities**，选择自己的 Apple ID 个人 Team。
2. 如提示 Bundle Identifier 已被占用，将 `com.layabubing.antigravitymobile` 修改为个人唯一标识（同时同步更新 `mobile/app.json` 中的 `expo.ios.bundleIdentifier`）。
3. 使用数据线连接 iPhone，在顶部设备列表选中真机后点击运行按钮直接安装并查看实时日志。

### 方式 C：开发阶段使用 Expo Go 快速预览界面

仅调试页面排版与局域网接口时，可在 iPhone 的 App Store 安装 **Expo Go**，随后在电脑端执行：

```powershell
cd mobile
npm start
```

使用 iPhone 相机扫描终端二维码即可在 Expo Go 中加载页面。涉及 SideStore URL Scheme 唤起与正式推送通知测试时，请使用方式 A 或方式 B 构建的 `.ipa` 真机包。

---

## 四、在苹果手机安装并配置七天自动续签

### 1. 首次部署 SideStore（无需安装官方完整版 iTunes 与 iCloud）

1. 确认已按前置步骤通过爱思助手完成苹果底层 USB 驱动安装，并用数据线将 iPhone 连接电脑且在手机上点击「信任此电脑」。
2. 下载 SideStore 官方 Windows 轻量安装工具 **`iLoader`**（默认使用远程 Anisette 服务，无需安装官方 iCloud），打开后登录 Apple ID，选择当前连接的 iPhone，一键安装 **SideStore** 并自动写入设备配对文件。
   - 也可使用爱思助手「工具箱 → IPA 签名」先将 `SideStore.ipa` 签名安装到 iPhone，再运行一次 `idevice_pair` 导出设备配对文件并导入 SideStore。
3. 在 iPhone 打开 App Store 已下载的 **LocalDevVPN**（或 StosVPN）并导入对应配对文件。
4. 打开 iPhone「设置 → 通用 → VPN与设备管理」，信任当前 Apple ID 的开发者证书。

### 2. 使用爱思助手直接签名安装（快速真机测试）

若当前仅需在真机上立即验收功能，可在爱思助手中进入「工具箱 → IPA 签名」，选择已下载的 `AntigravityMobile.ipa`，登录 Apple ID 完成签名后点击安装到 iPhone。通过该方式安装的应用满七天后需再次连接电脑重新签名；配置长期无电脑七天自动续签请按下方步骤通过 SideStore 安装。

### 3. 添加软件源并安装 AntigravityMobile

在 iPhone 开启 `LocalDevVPN` 后打开 **SideStore → Sources**，点击右上角加号添加以下任意一个源地址：

- **GitHub Release 远程源**：`https://github.com/layabubing/AntigravityMobile/releases/latest/download/source.json`
- **电脑局域网源**（需先将 `.ipa` 放入 `bridge/data/AntigravityMobile.ipa`）：`http://<电脑局域网IP>:18790/ios/source.json`

添加后在源内点击安装 `AntigravityMobile`。

### 4. 配置无电脑自动续签（iOS 快捷指令）

1. 打开 iPhone「快捷指令」→「自动化」→ 点击右上角加号创建个人自动化。
2. 触发条件选择「特定时间」（建议设为每天固定时段，例如每日 12:00），勾选「立即运行」并关闭「运行前询问」。
3. 依次编排以下五个动作：
   1. 设定 VPN：连接 `LocalDevVPN`。
   2. 等待：`2` 秒。
   3. SideStore：`Refresh All Apps`。
   4. 等待：`30` 秒。
   5. 设定 VPN：断开 `LocalDevVPN`。

### 5. 配置电脑端第五天自动重新签名

1. 在电脑端安装 `sideloader-cli`（Dadoum/Sideloader），并确保 `bridge/data/AntigravityMobile.ipa` 已就绪。
2. 在手机客户端「设置」页登记本机名称与 iOS UDID。
3. `bridge` 内置调度器每十五分钟检查一次设备证书剩余时间，当剩余时间小于四十八小时（满第五天）时自动调用 `scripts/ios-auto-resign.ps1` 完成重新签名并刷新到期时间。

---

## 五、苹果手机真机测试验收清单

### 1. 配对连接与网络权限测试

1. 打开手机端 `AntigravityMobile`，进入底部「设置」标签页。
2. 点击「扫描电脑端配对二维码」，首次弹窗时授予**相机权限**与**本地网络权限**。
3. 扫描电脑浏览器 `http://<电脑局域网IP>:18790/pair` 页面的二维码。
4. **验收标准**：
   - 页面显示「已建立实时连接」绿色圆点以及毫秒级往返延迟。
   - 「电脑 Antigravity」状态显示 `在线` 与当前 Language Server 版本号。
   - 完全关闭手机应用进程并重新打开后，应用能从 iOS Keychain（`expo-secure-store`）自动恢复连接，无需重复扫描二维码。

### 2. 多账号实时额度测试

1. 进入底部「额度」标签页，确认顶部胶囊显示「实时同步中」。
2. 点击右上角「添加账号」，分别验证 OAuth 网页登录与直接导入 Refresh Token 添加至少两个账号。
3. 下拉列表触发手动立即刷新。
4. **验收标准**：
   - 每个账号卡片准确展示备注名、邮箱、订阅等级（`FREE` / `PRO` / `ULTRA`）与最近更新时间。
   - 各模型进度条百分比与重置倒计时准确渲染；低额度呈现黄色预警，零额度呈现红色限流。
   - 在电脑端执行一次对话消耗额度后，手机端可实时同步或下拉更新最新剩余百分比。
   - 点击垃圾桶图标移除测试账号，确认电脑端加密存储同步移除且列表即时更新。

### 3. 电脑会话同步与远程下发任务测试

1. 进入底部「会话」标签页，对照电脑端 Antigravity 侧边栏检查会话列表。
2. 在顶部搜索框输入已有会话关键字，再点击「运行中」筛选按钮验证筛选逻辑。
3. 点击任意已有会话进入详情页：
   - 验证历史用户消息、助手回复与工具调用标签完整显示。
   - 点击「显示工具输出」切换显示与隐藏工具执行输出。
   - 在底部选择模型（`pro` / `flash` / `flash_lite`），输入一条测试任务（例如：`检查当前目录文件列表`）并发送。
4. 返回「会话」页点击右上角加号按钮，输入标题与任务内容新建会话。
5. 长按测试会话选择归档。
6. **验收标准**：
   - 手机端发送的任务立即出现在电脑端 Antigravity 对应会话并开始执行。
   - 会话状态自动切换为「运行中」，执行过程中手机端通过 WebSocket 自动刷新对话内容。
   - 电脑端任务执行完毕切换为「空闲」时，iPhone 收到本地完成通知。
   - 新建会话与归档操作在电脑端 Antigravity 同步生效。

### 4. iOS 七天自动续签中心测试

1. 进入「设置」页下方的「iOS 七天自动续签中心」。
2. 点击「登记 iPhone 设备跟踪七天倒计时」，填入设备名称与真实 UDID 并保存。
3. 点击「添加到 SideStore」与「一键唤起续签」。
4. 刷新完成后返回应用点击「已用 SideStore 刷新」。
5. 点击「电脑立即重签」测试电脑端重新签名链路（未配置 `sideloader-cli` 或未放入 `.ipa` 时应明确提示具体失败原因，并在设备卡片显示最近异常日志）。
6. **验收标准**：
   - 设备卡片正确显示七天剩余天数进度条与倒计时文字。
   - 点击唤起按钮能够正确拉起 SideStore 应用（验证 `LSApplicationQueriesSchemes` 生效）。
   - 点击「已用 SideStore 刷新」后剩余有效期重置为完整七天，同时自动注册第五天与第六天到期前本地通知提醒。

### 5. 断网重连与后台恢复测试

1. 关闭 iPhone Wi-Fi 五秒后再重新打开，或将应用切到后台一分钟后切回前台。
2. **验收标准**：WebSocket 客户端在三秒内自动重连，状态恢复为「实时同步中」，额度与会话列表保持最新。

---

## 六、常见问题排查

| 现象 | 排查项与处理方式 |
| --- | --- |
| 扫描二维码后提示网络请求失败或超时 | 确认电脑防火墙已放行 TCP `18790` 端口；确认电脑与 iPhone 在同一局域网网段且路由器未开启客户端隔离；检查 iPhone「设置 → 隐私与安全性 → 本地网络」中已开启 `AntigravityMobile` 权限。 |
| 手机连接桥接成功，但提示电脑 Antigravity 离线 | 确认电脑端已启动 Antigravity 桌面客户端；检查 `C:\Users\<用户名>\.gemini\antigravity\daemon\hub_*.json` 是否存在活跃实例文件。 |
| 点击「一键唤起续签」提示未检测到 SideStore | 确认手机已通过 SideStore 安装应用，且当前安装的是包含 `app.json` 原生配置的 `.ipa` 构建包（Expo Go 环境无法校验自定义 URL Scheme 白名单）。 |
| SideStore 刷新提示无法连接设备 | 确认 `LocalDevVPN` 处于开启状态，检查设备配对文件是否有效，以及免费 Apple ID 激活应用数量是否已达三个上限。 |
| 多账号额度显示鉴权失败 | 检查电脑端 `ANTIGRAVITY_OAUTH_CLIENT_ID` 与 `ANTIGRAVITY_OAUTH_CLIENT_SECRET` 是否与刷新令牌匹配，或在「额度」页重新授权绑定。 |
