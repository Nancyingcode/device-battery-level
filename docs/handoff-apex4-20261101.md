# 八爪鱼 4 电量接入与空间站异常交接文档

整理日期：2026-11-01，时区 Asia/Hong_Kong（UTC+08:00）。诊断阶段的设备状态核验于当日约 05:28；接手时应重新读取状态，不能把这个快照当作实时状态。

**后续变更：约 06:00 已按用户要求卸载空间站 4、移除其服务，并恢复空间站 3 使用。第 2 节是回退前的历史快照，最新应用环境见第 11 节。**

项目目录：`E:\Projects\2.4G-battery-viewer`。本文合并两个会话：

- [新增飞智八爪鱼4电量支持](thread://01a19371-bf1f-7f60-a7d2-9102b74cbac4?hostId=local)：增加托盘支持、迁移电量来源、升级空间站、固件升级后的验证，以及恢复设备识别。
- 当前会话：排查“空间站不显示电量、看起来像有线连接”，完成无线和 USB 的 XInput／DInput 对照、充电状态对照及交接整理。

## 1 接手先读

**手柄图标和读取通路已经实现，但本机的有效实时电量及空间站电池图标尚未恢复。不要把这次工作描述成电量问题已修复。**

已确认的故障链是：

1. 用户确认机身屏幕显示充电。
2. USB XInput 的设备信息应答中，电量／充电字节仍为 `00`；暂停官方后台后独立查询，连续三次结果相同。
3. USB DInput 直接读取原生 HID，同样得到 `00`。这条路径绕过了空间站 IPC、空间站解析器和飞智 XInput 过滤驱动。
4. 空间站 4.2.3.1 根据该字节得到 `Battery=0`；前端只在 `level > 0` 时显示电池图标，所以电池消失。

因此，**异常已经存在于手柄对外提供的状态数据中**，不能只靠调整托盘百分比换算、重启空间站界面或修复 XInput 解析解决。具体是固件状态、内部状态同步、硬件问题，还是尚未发现的协议条件，仍未区分。

另外，“有线连接误判”已经澄清：仅使用 2.4G 时，空间站显示的是外形接近 USB 插头的**接收器图标**，原始连接字段和服务返回也都表示无线。后来按诊断要求接入 USB 后，才真正显示有线图标。

## 2 目标与最后核验状态

原始目标是在现有 Rust 托盘工具中增加飞智八爪鱼 4，与 G703、K02BS 使用相同的设备轮廓和内部电量填充风格。后续优先级转为恢复官方空间站的电量显示，并解释机身与电脑端的状态差异。

### 2.1 设备和版本

| 项目 | 最后实测值 |
|---|---|
| 型号 | 飞智八爪鱼 4，型号 ID `84`／`0x54`，设备代码 `k2` |
| 手柄主控固件 | `6.8.3.7`，原先为 `6.8.2.8`；主控固件由用户手动更新 |
| 屏幕模块 | `0.2.0.3` |
| 扳机模块 | `0.3.0.8` |
| SI 模块 | `0.4.0.1` |
| ADC 版本字段 | `0.128.8.0`；不能仅凭这个版本字段诊断电池采样硬件 |
| 空间站 4 | `4.2.3.1`，安装于 `E:\software\FlydigiSpaceStation4` |
| 保留的空间站 3 | `3.4.3.3`，安装于 `E:\software\FlydigiSpaceStation` |
| 连接及模式 | 已从诊断用 DInput 切回 XInput，USB 直连；用户保持充电，2.4G 接收器按测试要求拔下 |
| 官方界面 | 已重新打开，进入在线八爪鱼 4 的控制页面；电池图标仍未恢复 |

### 2.2 后台与运行状态

| 服务／程序 | 对应路径 | 最后核验状态 |
|---|---|---|
| `Flydigi Space Station Service` | `E:\software\FlydigiSpaceStation4\SpaceStationService.exe` | Running，启动类型 Auto；最后核验为单个后台进程 |
| `FDGMonitorService` | `E:\software\FlydigiSpaceStation\Service\GameControllerService.exe` | Stopped，启动类型 Manual |
| 空间站 4 界面 | `E:\software\FlydigiSpaceStation4\Flydigi Space Station.exe` | 已恢复运行 |
| 本项目托盘 | `E:\Projects\2.4G-battery-viewer\target\release\battery-viewer.exe` | 本会话运行过短时 `apex4-probe`，未重新启动托盘常驻实例；接手时核对进程，不能沿用原会话早期“托盘已恢复”的表述 |

两个版本使用同一个独占驱动通道，不能认为两套后台可以同时正常读取。空间站 4 的多个 Electron 子进程不等于多个服务后台；判断后台重复应检查 `SpaceStationService.exe` 及实际路径。

升级空间站 4 前，旧配置备份保存在 [spacestation3-config.zip](E:/Projects/2.4G-battery-viewer/captures/flydigi-before-4-20261101-035748/spacestation3-config.zip)。本会话没有恢复出厂、再次刷写固件或改写空间站安装文件。

## 3 两个会话的探索过程

下表只列会影响后续判断的实验。时间均为 2026-11-01、UTC+08:00。

| 阶段 | 操作与观察 | 结论及证据 |
|---|---|---|
| 原会话早期 | 增加手柄托盘图标；先接入空间站 3 的电量缓存，曾显示 `≈0%` | 这不是可靠实时值，该通路后来被禁用 |
| 03:52 | 暂停旧后台，通过已安装过滤驱动发送只读 `A5 10`；三次查询两次应答、一次超时 | 型号 `84`，电量 `04`，无线字段 `00`。这是有效非零样本，见 [原始成功日志](E:/Projects/2.4G-battery-viewer/captures/apex4-live-20261101-035214.log) |
| 升级空间站后、充电前 | 用户授权安装空间站 4.2.3.1；关闭前端后从 `fcs.sock` 成功读取 | 服务返回 4/5 档，与原始 `04` 一致；项目按约 80% 显示，不是精确百分比 |
| 首次充电与取下唤醒 | 充电时在线列表一度没有手柄；取下唤醒后持续返回 `00` | 此后不能沿用充电前的 80% 充当实时电量；异常在时间上出现在该阶段，但尚未证明是哪一步导致 |
| 旧固件后续复验 | 分别关机开机、重插接收器、USB 直连、重启服务 | 有效电量未恢复；还发现服务停止后旧后台进程残留，清理后恢复识别，但电量仍为 `00` |
| 用户更新固件后，约 04:29 | 主控更新为 6.8.3.7；USB、2.4G 重启后复验；暂停官方后台进行独立原始查询 | 无线独立查询两次 `00`、一次超时。见 [固件复验记录](E:/Projects/2.4G-battery-viewer/captures/apex4-verification-20261101-0429.json) |
| 原会话末尾 | 用户手动重新启用服务后，空间站不能识别，但游戏输入仍可用 | 清理已核验路径的旧后台并重启后，用户确认“现在能找到了”；电量问题未解决 |
| 本会话 05:16—05:17 | 用户确认只用 2.4G、没有线和底座；检查最新 30 条官方原始应答及前端图标素材 | 30 条均为电量 `00`、连接 `00`；图标是 receiver，不是 wired |
| 05:17—05:18 | 无线 DInput 直读两次，切换后超过 30 秒仍测试 | `04B4:2412`、`MI_02`、`0xFFA0`，电量 `00`；见 [无线 DInput 日志](E:/Projects/2.4G-battery-viewer/target/release/logs/apex4-20261101-051802.log) |
| 约 05:20 | 用户切回 XInput，背面开关关机、拔接收器、断开充电约 30 秒，再重连 | 仍为 `00`；用户随后确认机身电池图标完全空或低电量闪烁。这使“真实低电量”成为可能，但不足以解释后面的充电差异 |
| 约 05:22 | 拔掉接收器，USB 数据线直连；用户确认机身显示充电 | 电脑识别为 `Flydigi APEX 4`、USB，原始电量仍 `00`，没有充电标志 |
| 05:24:57—05:24:58 | 退出前端、暂停 4.x 后台，独立执行三次只读 `A5 10`，随后自动恢复后台 | 3/3 成功应答，均 `model=84 batteryRaw=00 connection=1`；见 [USB 独立查询日志](E:/Projects/2.4G-battery-viewer/captures/apex4-native4-20261101-052444.log) |
| 05:26:46 | 保持 USB 充电，仅切 DInput，以原生 HID 绕过 XInput 过滤驱动 | 仍为 `00`，连接为 USB；见 [USB DInput 日志](E:/Projects/2.4G-battery-viewer/target/release/logs/apex4-20261101-052646.log) |
| 05:26:48 | 经用户明确授权，向官方接口提交型号及现有模块版本查询更新 | 返回 `code=0`、`main_chip=null`，未提供其他模块更新；这是当时该请求的结果，不是“永远没有更新” |
| 05:27—05:28 | 用户切回 XInput，恢复空间站界面，核验服务和设备 | XInput／USB、官方后台 Running、界面在线；电量异常保留，诊断结束 |

## 4 协议和数据解释

### 4.1 XInput 设备信息

- 本机接口为 `045E:028E`，兼容 Xbox 360。通用 XInput 的“有线／满电”兼容信息不能代表真实连接和电量。
- 接收器的产品字符串实测为 `Flydigi VADER3`，直连手柄为 `Flydigi APEX 4`。不能据接收器字符串误判成黑武士 3。
- 独立诊断使用已安装的 `\\.\XboxFilter` 与 `\XboxFilterPort`；需管理员权限，并且会与官方后台争用独占通道。
- 已验证设备信息查询帧：`A5 10 00 00 00 00 00 00 00 00 00 00 00 00 B5`。

下表使用包含标准输入前缀的原始 32 字节应答，索引从 0 开始：

| 索引 | 含义 | USB 充电时实测 |
|---|---|---|
| 14、15 | 应答标记和命令 | `A5 10` |
| 16 | 型号 | `54`，即十进制 84 |
| 21、22 | 主控固件字节 | `37 68`，按半字节解析为 6.8.3.7 |
| 23 | 电量及充电状态 | `00` |
| 25 | 连接类型 | `01` 为 USB；此前无线为 `00` |

空间站 4 的解析规则：电量字节高半字节为 1 时，将服务电量设为 6（充电）；否则使用低半字节的档位。当前 `00` 的高、低半字节均为 0，因此电脑端没有收到充电状态。

### 4.2 DInput 原生 HID

- VID/PID：`04B4:2412`；电量通道为 `MI_02`、usage page `0xFFA0`。
- 无线接收器实测输入／输出长度为 32／32；USB 直连实测为 32／64。应使用枚举到的 report 长度，不固定假设输出为 32 字节。
- 只读查询：`05 EC`，后续补零。当前实现按 HID 输出长度发送。
- 当前项目按包含 report ID 的 32 字节应答解析：`report[0]=04`、`report[15]=EC`、型号在 `[3]`、电量在 `[11]`、连接类型在 `[13]`。
- 官方 DInput 日志会剥掉 report ID，电量在其日志载荷中对应索引 10。不要把这两种缓冲区偏移混用。
- 普通 `04 FE` 输入报文的相同位置可能是传感器数据，不能当电量解析。

### 4.3 档位与零值

- 正常非零档位 1—5，项目按 20% 步进显示；`04` 是 4/5 档、约 80%，不是高精度百分比。
- 服务枚举 6 表示充电，不包含可信剩余百分比，不能自动显示 100%。
- `00` 可能涉及低电量、初始化或状态异常，**不能仅凭这个字节认定“真实 0%”“尚未就绪”或“没有充电”**。
- 用户曾先后描述机身图标全亮、空电／低电量、接入 USB 后显示充电；这些是不同时间点的用户观察，不是精确容量测量，也不是经过验证的完整充放电曲线。

### 4.4 空间站服务和界面

- 命名管道：`\\.\pipe\fcs.sock`；帧头为 `FDG_PROTOCOL\n`，随后是 4 字节小端长度和 Protobuf 载荷。
- 项目日常只发 `GetConnectedDevices=4097`，也解析 `DeviceConnectionChanged=4098`；诊断脚本还查询 `GetDeviceDetailInfo=4099`。
- 本机 4.2.3.1 的管道只容纳一个状态客户端。界面运行时，本工具常得到错误 231（所有管道实例正在使用）；必须区分“管道占用”和“设备返回零”。
- 完全退出空间站前端、保留后台，才可通过该管道读取。普通最小化不释放管道。
- 空间站前端 `ConnectTypeComponent-D3AqVeQo.js` 中，电池组件使用 `level > 0` 决定可见性。`receiver-KrHMAu6J.js` 和 `wired-Dz7FEKhf.js` 是不同素材，外形相近。

## 5 已纠正的判断和未确定事项

| 先前判断 | 当前准确表述 |
|---|---|
| “空间站显示有线，但实际无线” | 无线时看到的是接收器图标；原始字段及服务识别正确。USB 测试时才是有线 |
| “旧空间站读到 0%，所以手柄没电” | 旧版按 `0x62…0x72` 范围处理本机 `04`，产生错误零值；旧缓存通路已禁用 |
| “00 一定是未就绪” | 不能一概而论；机身低电量时也可能出现 00，充电时仍为 00 又证明不能只按低电量解释 |
| “暂停或重启官方服务能恢复电量” | 清理残留后台恢复过设备识别，但没有恢复有效电量；两类问题要分开 |
| “空间站 4 的后台就是 FDGMonitorService” | 本机 3.x 是 FDGMonitorService，4.2.3.1 是 Flydigi Space Station Service |
| “空间站 3 服务停止，所以打开 3 也不会自动启动” | 已检查旧版启动逻辑，它会尝试启动 FDGMonitorService；Manual 不等于 Disabled，单看停止状态不能解释启动失败 |
| “原始 XInput 查询已排除所有驱动问题” | 原始 XInput 仍走飞智过滤驱动；直到本会话 USB DInput 原生 HID 对照，才进一步绕过这一层 |
| “固件升级即可修复” | 用户升级至 6.8.3.7 后仍复现；官方说明仅提优化连接体验，不能承诺修复电量 |
| “问题由之前操作导致” | 异常发生在探索期间，充电前存在非零样本，充电／重连后持续为零；尚无受控证据证明具体操作是原因 |

已经排除的是：空间站界面、IPC、旧版百分比换算或 XInput 过滤驱动**单独造成当前全部现象**。尚未证实电池坏、充电电路坏、屏幕 MCU 故障或主控固件某个确定缺陷，也未证明电池无法实际充入电。

空间站 SDK 中已检查到的信息、屏幕、状态类命令，没有发现针对 k2 的另一条独立实时充电读取接口。`ExtraInfo` 提供模块版本；不能把模块版本或屏幕设置字段当成电量。

## 6 代码与工作区状态

项目是 Rust、无第三方 crate、手写 Win32 绑定，使用 Cargo 和 [Cargo.lock](E:/Projects/2.4G-battery-viewer/Cargo.lock)。当前分支为 `master`，工作区含未提交改动；本会话没有 commit 或 push。

### 6.1 八爪鱼支持相关文件

| 文件 | 当前职责 |
|---|---|
| [src/flydigi.rs](E:/Projects/2.4G-battery-viewer/src/flydigi.rs) | 设备识别、DInput 查询与校验、XInput 服务分支、跨进程查询锁、`apex4-probe` |
| [src/flydigi_service.rs](E:/Projects/2.4G-battery-viewer/src/flydigi_service.rs) | 有界 IPC 读写、Protobuf 解析、档位／充电、空设备列表与超时区分 |
| [src/main.rs](E:/Projects/2.4G-battery-viewer/src/main.rs) | 新模块和命令入口，`once` 增加八爪鱼 |
| [src/icon.rs](E:/Projects/2.4G-battery-viewer/src/icon.rs) | `Glyph::Gamepad` 和同风格电量绘制 |
| [src/preview.rs](E:/Projects/2.4G-battery-viewer/src/preview.rs) | 三类设备的样式和尺寸预览 |
| [src/tray.rs](E:/Projects/2.4G-battery-viewer/src/tray.rs) | 第三枚图标、轮询、提示与菜单 |
| [src/battery.rs](E:/Projects/2.4G-battery-viewer/src/battery.rs) | 共享 Reading 状态及充电展示 |
| [README.md](E:/Projects/2.4G-battery-viewer/README.md) | 使用说明与历史验证结果；主要电量记录停留在原会话阶段，最新 USB DInput 证据以本交接文档为准 |

本会话接手时，上述修改已经存在。随后主要执行诊断、读取安装文件、生成本地证据，没有为显示一个数字而修改电量解析逻辑。另有 `tools/dump_k02bs_report.py`、`tools/report_dump.py` 的既有未跟踪文件，属于其他设备工作，不能混入八爪鱼修改或擅自清理。

### 6.2 需要知道的代码限制

- 服务路径把 0／缺失档位显示为“电量档位尚未就绪”。这只是现有文案，不能作为本机异常原因的证据；以后可改成更中性的未知状态，但文案修改不会恢复设备上报。
- DInput 当前 `raw=00` 时返回 `percent=None`，同时 `charging=Some(false)`。结合机身充电对照，该 false 仅代表报文字段未置位，不能当作真实“未充电”的可靠判断；这是可进一步审视的状态语义，不是已经修好的地方。
- 正常托盘不暂停官方后台、不接管驱动、不改映射。独占原始驱动查询属于诊断脚本，不能塞进日常 10 秒轮询。
- 原会话有测试、图标预览与 Release 构建通过的记录；这些验证不等于硬件电量恢复。本会话仅重新执行了 `cargo.exe check --locked` 并通过，没有重新跑整套 lint／test／build。
- 本会话执行 `pwsh -File build.ps1 check` 曾出现 `unexpected argument 'h'`；直接调用 Cargo 检查通过。构建包装脚本的这次异常未进一步修复，不要将其归因为电量代码编译失败。

## 7 可复用工具及副作用

| 文件 | 用途与限制 |
|---|---|
| [tools/apex4-live-probe.ps1](E:/Projects/2.4G-battery-viewer/tools/apex4-live-probe.ps1) | 通过已安装过滤驱动发送只读 `A5 10`，默认三次；需管理员权限；运行中的 4.x 后台会触发拒绝执行。可临时停旧服务并在 finally 恢复，不适合当成普通轮询 |
| [target/probe-with-paused-flydigi4.ps1](E:/Projects/2.4G-battery-viewer/target/probe-with-paused-flydigi4.ps1) | 先校验 4.x 服务安装路径，停止服务，清理该路径的残留后台，调用上述探针，finally 恢复服务。会短暂停用依赖后台的映射；已用于 USB 充电对照，无新变量不必重跑 |
| [target/restart-flydigi4-service.ps1](E:/Projects/2.4G-battery-viewer/target/restart-flydigi4-service.ps1) | 恢复单一后台；先核验路径，不按进程名字盲杀 |
| [target/inspect-fcs.ps1](E:/Projects/2.4G-battery-viewer/target/inspect-fcs.ps1) | 诊断用 IPC 客户端，依赖提取的 Protobuf DLL；会发 Init 和设备列表查询。`TraceSeconds > 0` 会临时打开官方日志并恢复原值，因此并非所有参数都完全无状态变化 |
| [target/inspect-fcs-detail.ps1](E:/Projects/2.4G-battery-viewer/target/inspect-fcs-detail.ps1) | 在上述脚本基础上读取详情和配置；要在调用者保留 `$detailResult`，需用 PowerShell 点源调用 |
| [target/inspect-flydigi.ps1](E:/Projects/2.4G-battery-viewer/target/inspect-flydigi.ps1) | .NET 反射和 IL 只读分析，已用于核对官方解析器；不是设备命令执行器 |

服务报告 Stopped 后，旧 `SpaceStationService.exe` 仍可能存活；本会话独立采样前也遇到过。恢复步骤必须校验实际可执行文件路径，再核对服务 PID 与后台数量，不能只看一次服务状态。

本机沙箱内的 CIM 查询或管道访问可能返回拒绝访问；提权到宿主权限后可正常读。错误 5（访问被拒）、错误 231（接口被占用）、成功应答中的电量 0，属于不同问题。宿主权限放行也不等于 Windows 管理员身份，独占驱动诊断仍可能需要用户确认 UAC。

## 8 接手顺序与验收条件

1. **先读证据、核对状态。** 确认当前连接方式、机身是否仍显示充电、4.x 后台是否单实例，以及是否正在运行空间站 3 或托盘。读取外部规则 [AGENTS_condition_rules.md](C:/Users/30728/.codex/global-rules/AGENTS_condition_rules.md)，保留工作区已有未提交改动。
2. **优先获得新变量。** 尚未完成足够长的充电前后对照，也没有测量实际充入容量。可以在用户愿意配合时记录机身电量是否增长，并比较同一时刻的原始字节；不要把用户看到充电图标直接等同于电池已成功充入电。
3. **若需继续区分主机与设备，可做另一台电脑的官方软件对照。** 这项尚未执行。它比重复本机服务重启更能提供新证据；当前用户没有授权安装其他驱动或进行恢复出厂。
4. **将明确证据交给飞智确认。** 重点问题是“机身显示充电时，k2／6.8.3.7 的 USB XInput 和 USB DInput 状态字节均为 00”。询问该型号是否存在状态同步条件、已知固件问题或官方恢复方法。尚未联系／发送日志给厂商；发送需要用户明确指示。
5. **代码语义修正与硬件恢复分别验收。** 可以改进“未知／未就绪／字段未置位”的文案和状态，但不能把强制显示电池、把零改成满电或缓存 80% 当成恢复实时电量。

修复的最低验收条件：

- 用户确认的实际连接与报文、服务、界面一致。
- 充电时获得有依据的充电状态；断开充电后状态能更新，不沿用旧读数。
- 电量档位可重复读取且含义明确；零值与初始化／故障的歧义得到处理。
- 睡眠唤醒／重连后能恢复，且不产生重复后台、不夺走官方映射通道。
- 若修代码，按项目配置运行适用检查；若只是诊断，明确记录验证范围。

**不要无新变量重复**：单纯重开界面、重复重启服务、无线和 USB 切换、XInput 和 DInput 切换、30 秒关机加接收器断开、再次升级到已经安装的 6.8.3.7。这些组合已做过。也不要盲发厂商命令、改系统驱动、降级／重刷固件或恢复出厂来碰碰运气。

此前关于机身电量常显的支线没有完成写入：原会话发现 4.2.3.1 隐藏了相关状态栏开关，随后优先排查电量异常。不能声称已经开启常显，也不要将其与电脑端电量上报混为一谈。

## 9 最小复核命令

以下命令在 PowerShell 中执行。GUI 子系统 exe 不适合用 `& exe` 后立即读取结果；应等待进程完成，并读取 exe 同目录的日志。

```powershell
$repo = 'E:\Projects\2.4G-battery-viewer'
$exe = Join-Path $repo 'target\release\battery-viewer.exe'

# 只查询设备身份和电量；XInput 时若前端占用管道，会明确报告占用。
Start-Process -FilePath $exe -ArgumentList 'apex4-probe' -WindowStyle Hidden -Wait
$probeLog = Get-ChildItem -LiteralPath (Join-Path $repo 'target\release\logs') -Filter 'apex4-*.log' |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
Get-Content -LiteralPath $probeLog.FullName

# 只读核对服务；不能用 Stopped 推导后台进程已经退出。
Get-Service -Name 'FDGMonitorService', 'Flydigi Space Station Service' |
    Format-Table Name, Status
Get-Process -Name SpaceStationService, GameControllerService, battery-viewer -ErrorAction SilentlyContinue |
    Select-Object Id, ProcessName, Path

# 本会话已验证通过的编译检查。
Set-Location -LiteralPath $repo
& "$env:USERPROFILE\.cargo\bin\cargo.exe" check --locked
```

需要查看官方详情时，先完全退出空间站前端并确认无前端进程残留，保留服务；这会临时改变用户界面状态，完成后恢复：

```powershell
. 'E:\Projects\2.4G-battery-viewer\target\inspect-fcs-detail.ps1'
$detailResult.GetDeviceDetailInfo.ControllerInfo.Parent |
    Select-Object DeviceCode, DeviceType, ConnectType, IsConnected, Battery, FirmwareVersion
$detailResult.GetDeviceDetailInfo.ControllerInfo.Firmwares.ToString()
```

上述诊断脚本依赖 [target/flydigi4-inspect](E:/Projects/2.4G-battery-viewer/target/flydigi4-inspect) 中的本地程序集。它们属于当前机器的诊断产物，不是新 checkout 自动具备的项目依赖。

## 10 证据和参考索引

### 10.1 首先保留的文件

| 内容 | 路径 |
|---|---|
| 本会话综合记录，包含最终恢复状态 | [apex4-space-station-diagnosis-20261101.json](E:/Projects/2.4G-battery-viewer/captures/apex4-space-station-diagnosis-20261101.json) |
| 最初非零 `04` 样本 | [apex4-live-20261101-035214.log](E:/Projects/2.4G-battery-viewer/captures/apex4-live-20261101-035214.log) |
| 原会话升级固件后的汇总 | [apex4-verification-20261101-0429.json](E:/Projects/2.4G-battery-viewer/captures/apex4-verification-20261101-0429.json) |
| 升级后无线独立查询 | [apex4-native4-20261101-042853.log](E:/Projects/2.4G-battery-viewer/captures/apex4-native4-20261101-042853.log) |
| 本会话 USB 充电独立查询，含服务恢复 | [apex4-native4-20261101-052444.log](E:/Projects/2.4G-battery-viewer/captures/apex4-native4-20261101-052444.log) |
| 无线 DInput | [apex4-20261101-051741.log](E:/Projects/2.4G-battery-viewer/target/release/logs/apex4-20261101-051741.log)、[apex4-20261101-051802.log](E:/Projects/2.4G-battery-viewer/target/release/logs/apex4-20261101-051802.log) |
| USB DInput 充电 | [apex4-20261101-052646.log](E:/Projects/2.4G-battery-viewer/target/release/logs/apex4-20261101-052646.log) |
| 最后恢复 XInput 的枚举记录 | [apex4-20261101-052741.log](E:/Projects/2.4G-battery-viewer/target/release/logs/apex4-20261101-052741.log) |
| 当前模块版本的官方更新查询结果 | [apex4-all-module-firmware-check-20261101.json](E:/Projects/2.4G-battery-viewer/captures/apex4-all-module-firmware-check-20261101.json) |
| 官方后台原始心跳日志 | [service_log_20261101_002.txt](E:/software/FlydigiSpaceStation4/Logs/service_log_20261101_002.txt)，服务重启后也可能写入同目录其他滚动文件 |
| 官方解析器 IL | [flydigi4-battery-il.txt](E:/Projects/2.4G-battery-viewer/target/flydigi4-battery-il.txt)、[flydigi4-extra-battery-il.txt](E:/Projects/2.4G-battery-viewer/target/flydigi4-extra-battery-il.txt) |
| 官方界面组件副本 | [ConnectTypeComponent-D3AqVeQo.js](E:/Projects/2.4G-battery-viewer/target/flydigi4-ui-inspect/ConnectTypeComponent-D3AqVeQo.js) |

`captures/`、`target/`、日志及部分压缩包被 `.gitignore` 忽略。**提交本 Markdown 不会自动带上证据和诊断脚本**；跨机器交接时需另行保留必要文件。日志可能包含设备标识或本机路径，对外分享前按实际需要筛选，不要默认上传整份安装目录或全部日志。

综合 JSON 的顶层 `verified_at` 和 `user_confirmed_connection` 是早期无线阶段信息；最终状态请读 `restored_state`，USB 充电结果请读 `usb_charging_test` 和 `usb_dinput_charging_test`。

### 10.2 官方更新查询的授权与范围

本次向 `https://api.flydigi.com/pc/Update/firmware` 查询时，自动审批曾因未明确授权外发设备元数据而拒绝。用户随后明确允许发送型号 `k2/84`、应用版本 `4.2.3.1`、主控 `6.8.3.7`、屏幕 `0.2.0.3`、SI `0.4.0.1`、扳机 `0.3.0.8`，查询才成功完成。没有发送设备 MAC、账号、完整日志，没有下载或刷写固件；该授权不等同于对外上传诊断文件或执行升级。

### 10.3 协议背景资料

- [Apex 4 实机协议记录](https://github.com/uiltonlopes/flydigi-space-station-mac/blob/main/docs/protocol.md)：设备信息字段、XInput／DInput 帧格式、无线初始化现象。
- [空间站 4 接口与模块分析](https://github.com/uiltonlopes/flydigi-space-station-mac/blob/main/docs/spacestation4-analysis.md)：k2 命令和模块版本、官方更新查询结构。
- [OpenFlydigi 电量及设备状态分析](https://github.com/mkaliaha/openflydigi/blob/main/docs/device-settings.md)：官方 SDK 档位／充电解析的旁证；其中部分硬件实测针对 Apex 5，不能代替本机 Apex 4 证据。

这些资料用于解释协议；本机结论应优先依据上述原始应答、安装版本的解析器、UI 素材和用户在对应时间点的观察。

## 11 后续操作：卸载 4，恢复 3

2026-11-01 约 05:54—06:00，用户明确要求卸载空间站 4、去掉对应服务，并恢复空间站 3 使用。已完成：

- 备份两版配置后，运行空间站 4 的官方卸载程序；退出码为 0，卸载日志确认无需重启。
- 空间站 4 的程序、Windows 卸载项及 `Flydigi Space Station Service` 服务均已移除，未发现对应后台进程。安装目录只残留少量配置／缓存文件。
- 空间站 3 的 `FDGMonitorService` 已恢复 Running，设为 Automatic，服务程序仍是 `E:\software\FlydigiSpaceStation\Service\GameControllerService.exe`。
- 空间站 3.4.3.3 已打开并保持运行；界面显示八爪鱼 4 在线、XInput，配置页面可用。本次回退没有重新验证或解决电量上报异常。
- 原有快捷方式 [FlydigiSpaceStation.exe - 快捷方式.lnk](<C:/Users/30728/Desktop/03_工具/FlydigiSpaceStation.exe - 快捷方式.lnk>) 可继续使用；目标及工作目录都指向空间站 3。

启动时发现旧版依赖当前工作目录写入相对路径 `logs\Error`。首次由通用启动器启动时，继承了 Codex 的受保护目录并因写日志被拒而崩溃；随后改用 `WorkingDirectory=E:\software\FlydigiSpaceStation` 启动，界面正常。后续启动应保留正确工作目录，不要通过放宽受保护目录权限解决。

此次备份和执行记录位于 [flydigi-rollback-to3-20261101-055409](E:/Projects/2.4G-battery-viewer/captures/flydigi-rollback-to3-20261101-055409)，包含两版配置 ZIP、原服务配置、官方卸载日志、管理员执行日志及 [最终状态](E:/Projects/2.4G-battery-viewer/captures/flydigi-rollback-to3-20261101-055409/final-state.json)。非管理员读取器看不到管理员进程的完整路径，不能把空 Path 当成进程不存在。

## 12 3.x 复读通路的实现与验证（2026-11-01 06:20—06:45）

用户确认卸载空间站 4、按空间站 3 继续之后，本会话完成了「4 卸载后读取链整条断掉」的修复。**这不等于电量已恢复：设备端上报仍是 `0`，托盘只会显示未知。**

### 12.1 取证结论

| 项 | 实测 |
|---|---|
| 3.x 后台 | `FDGMonitorService` = `E:\software\FlydigiSpaceStation\FlydigiSpaceStation\Service\GameControllerService.exe`（`sc qc` 比本文第 2 节的旧短路径多一层目录，代码不得硬编码旧路径） |
| 端口方向 | 服务在 `0.0.0.0:7778` 收，已连接发送端固定指向 `127.0.0.1:7777`；界面运行时 7777 被 `FlydigiSpaceStation` 进程占用 |
| 帧格式 | `LibCommon.DataTransCommandBuilder`：`BuildMsgCmd`=key 1、`BuildHeartCmd`=key 2（正文 `yyyy-MM-dd HH:mm:ss Heartbeat`）、`BuildEventMsgCmd`=key 3；头 4 字节为大端 key + 大端正文字节数，正文 UTF-8 JSON |
| 解帧 | `FDGPackageInfo..ctor`：`key=buf[0]*256+buf[1]`、`body=UTF8(buf[4..])`、`key==2` 判心跳 |
| 动作码 | `FDGComPtoAction`：`UpdateGamepadInfo=0`、`GamepadConnect=1`、`UpdateGamepadInfoNotify=3`；`FDGTransData.ProcessReceiveData` 中 `ActionNew=1` 即「客户端主动获取手柄信息」 |
| 3.x 自身电量 | `servers_log_2026-11-01.txt` 里 `BatteryPercent` 只有 `-1`（18 次）与 `0`（9 次），日志无任何原始帧十六进制；3.x 换算是 `clamp(raw,98,114) → (raw-98)/16*100`，即已废弃的 `0x62…0x72` 旧范围 |
| 命名管道 | 3.x 的 `FlydigiGameControllerService`（另一处字面量 `...222`）实测不存在，不能作为数据源 |
| 真实日志路径 | 重启后的新进程写 `E:\software\FlydigiSpaceStation\FlydigiSpaceStation\Service\logs\servers_log_2026-11-01.txt`，同目录 `port.txt` 恒为 `7777`；`...\SpaceStation\Service\logs` 那份是旧路径，**它停写不等于服务停摆**（先前据此误判过残留进程） |

### 12.2 代码改动

- 新增 [src/flydigi_ss3.rs](E:/Projects/2.4G-battery-viewer/src/flydigi_ss3.rs)：3.x 本地 UDP 只读数据源，含帧构造/解帧、手写 JSON 成员切分（嵌套对象整体保留，避免 `ExtChipInfo` 里的同名字段串味）、`ActionData` 包装层还原、`IsConnect` 布尔解析。
- [src/win.rs](E:/Projects/2.4G-battery-viewer/src/win.rs)：按项目风格补零第三方 crate 的 `ws2_32` 绑定（`WSAStartup` / `socket` / `bind` / `sendto` / `recvfrom` / `setsockopt` / `closesocket`，含 `WSADATA` 408 字节与 `SOCKADDR_IN` 16 字节的 ABI 断言）。
- [src/flydigi.rs](E:/Projects/2.4G-battery-viewer/src/flydigi.rs)：无 DInput 通道时回退链改为「4.x 管道 → 3.x UDP」，不再让整条读取链死在被卸载的 4.x 上。
- [src/main.rs](E:/Projects/2.4G-battery-viewer/src/main.rs)：注册 `mod flydigi_ss3;`。

### 12.3 验证范围

- `cargo check --locked` 通过；`cargo test --locked` 28 项全部通过。
- 期间遇到 `target\debug\.cargo-build-lock` 写入被拒（os error 5），按沙箱 ACL 流程诊断后确认是目录缺少写权限，已修复并 `verified`；回滚命令与报告在 `E:\Projects\acl-recovery-20261101`。
- **实机验证（06:29—06:41）**：用户关闭空间站界面、确认手柄已开机后，`once` 与 `apex4-probe` 都走到 3.x 分支并成功绑定 7777，但发往 `127.0.0.1:7778` 的心跳、以及按界面实际形状（`ActionData="client get gamepad Info"`、`ActionNew=1`）构造的 key=1 请求，**全部零回包**（`total_datagrams=0`，程序报 `WSA 10060`）。
- **已排除编解码问题**：改用**同一个**绑定 `127.0.0.1:7777` 的 socket 收发，并分别绑定环回与 `0.0.0.0`，结果相同；服务端真日志（见 12.1 的新路径）探测前后行数不变（421 行），连「收到帧」的痕迹都没有，所以不是字段名或序列化方式写错后被静默丢弃。
- **已排除残留进程**：用户以管理员重启服务后 PID 由 60112 变为 59400（发送端 57601→7777），零回包完全复现。
- **120 秒被动监听同样为 0**：服务不会主动向 7777 推送，见 [ss3-listen-20261101-0640.log](E:/Projects/2.4G-battery-viewer/captures/ss3-listen-20261101-0640.log)。
- **界面能通、第三方不通**：真日志里 `06:18:26 客户端主动获取手柄信息:client get gamepad Info` 说明协议形状本身可用，差别在受信任客户端与启动顺序；界面侧的 `NamedPipeClientStream` 与 `port.txt` 约定尚未查明。
- **协议连通性仍未证实**：「事件帧能收到、字段能解析」目前只有单测覆盖，不是实机结果。另注：2.4G 接收器模式下 XInput 产品串实测为 `Controller (Flydigi VADER3)`，属正常，不能当手柄掉线的证据（`Flydigi APEX 4` 是 USB 直连时的串）。

### 12.4 不变的口径

接上 3.x 修的是「4 卸载后读取链断掉」这个真实缺陷。设备端第 11 字节仍是 `00` 时，托盘只显示未知；`BatteryPercent` 为 `-1`/`0` 不得显示成 0%，也不得回填旧百分比。

### 12.5 处置决定（2026-11-01 06:44）

用户确认：**3.x 分支保留**，按「拿不到就如实显示未知」继续，不移除该通路。代价是 XInput 模式下当 3.x 后台在位时，每次轮询多约 2 秒等待；失败文案明确写「零回包，需要重启 FDGMonitorService」，不把未知当 0%。

### 12.6 仍需的下一步

- 3.x 只对界面回包的机制尚未查明（界面侧 `NamedPipeClientStream` 的 `FlydigiGameControllerService` / `...222` 字面量与 `port.txt` 的约定不清楚）；要打通需逆向界面与服务端的握手顺序，工作量和不确定性都大。
- 电量主线未变：设备端 `A5 10` 应答索引 23 与 DInput `0xEC` 载荷索引 10 都持续为 `00`，两条独立协议同时为 0，说明是设备端上报而非本机解析。
- 交厂商确认的请求仍未发出，需要用户明确指示。

## 13 驱动路径修复后的空间站 4 电量复验（2026-11-01 07:24）

**当前已恢复可读：空间站 4.x 服务连续三次返回八爪鱼 4 电量档位 4，即约 80%。** 本节更新此前“当前仍为 00／未恢复”的状态结论；历史样本仍保留，不能把本次成功反推为此前每个零值的原因均已查明。

本次先完整阅读用户提供的 `C:/Users/30728/Documents/ChatGPT/日常/飞智空间站4-八爪鱼4识别故障定位与修复记录.md`。其中记录的驱动修复已由另一会话完成，本次没有重跑修复脚本。当前安装目录为 `E:/software/Flydigi Space Station`，不再使用前文旧目录推断现场状态。

### 13.1 当前证据

- 实时核对 `Xbox360Filter64.sys` 为 `RUNNING`，退出码 0；`Flydigi Space Station Service` 为 Running，服务 PID 15972，仅一个 `SpaceStationService.exe` 后台。此次未停止或重启后台。
- 当前服务日志 `E:/software/Flydigi Space Station/Logs/service_log_20261101_001.txt` 在 07:18:08.374 记录的设备信息应答为：

  ```text
  00-14-00-00-02-00-00-00-00-00-00-00-00-00-A5-10-54-94-90-95-54-37-68-04-02-00-02-00-00-00-B7-00
  ```

  型号字节为 `54`，电量字节索引 23 为 `04`。这是修复后日志中的历史应答，不能单独作为当前实时读数；后续通过服务查询交叉验证。
- 只读解析当前安装目录的 `resources/app.asar`：首页 `index-B_qlkK1d.js` 传入 `level:e.battery`，侧栏 `index-DT4MRSON.js` 传入 `level:c.parent.battery`；均复用 `ConnectTypeComponent-D3AqVeQo.js` 的电池组件，按档位选择 `Power0` 至 `Power6`，其中 0 隐藏、4 使用绿色 `Power4` 素材。该组件与旧取证副本仅尾部空白不同；`Power4-CZfve699.js` 字节一致。没有修改安装包或界面代码。

### 13.2 实际读取结果与共存限制

| 时间（UTC+08:00） | 前端状态 | `apex4-probe` 结果 |
|---|---|---|
| 07:23:42 | 空间站配置页打开 | 错误 231：所有管道实例正在使用；程序明确显示接口被界面占用 |
| 07:24:28 | 空间站前端完全退出，后台保留 | `command=4097 bytes=183`，`k2 connected=true battery_level=Some(4)` |
| 07:24:31 | 同上 | 相同，4/5 档，约 80% |
| 07:24:34 | 同上 | 相同，4/5 档，约 80% |

以上日志分别保存在 `target/release/logs/apex4-20261101-072342.log`、`apex4-20261101-072428.log`、`apex4-20261101-072431.log`、`apex4-20261101-072434.log`。使用已有 release 程序，未修改 Rust 读取逻辑、设备配置或驱动。查询仅发送 `GetConnectedDevices`，没有接管过滤驱动。测试后重新打开空间站，首页恢复八爪鱼 4 绿色连接状态与电量图标，并返回配置页。

空间站前端独占 `fcs.sock` 的限制仍在：日常使用本项目托盘读取时，需要完全退出空间站主程序并保留服务。只最小化界面不能视为通道已经释放。此次没有实现前端与托盘同时读取，也没有把日志里的旧值当成实时回退。

### 13.3 验证边界

三次成功查询证明现有 4.x 读取通路现在可用，读到的是官方服务当前状态快照；不是精确到 1% 的电量，也没有证明电量会随充放电持续更新。未执行充电、放电、手柄休眠／唤醒、接收器重插或 Windows 重启测试。此次仅更新 README 与交接记录，保留所有已有未提交代码；未 commit 或 push。
