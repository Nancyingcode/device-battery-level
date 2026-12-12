# 2.4G Battery Viewer

任务栏（通知区）小工具：为本机的 2.4 GHz 无线设备各显示**一个独立图标**，默认通过鼠标机身、耳机耳罩和手柄机身的内部填充显示电量，悬浮提示可查看百分比。Rust 编写，不依赖第三方 crate，Win32 绑定全部手写。

## 本机实测结果

| 设备 | 连接方式 | 电量来源 | 实测 |
|---|---|---|---|
| 罗技 G703 LIGHTSPEED | 接收器 `USB\VID_046D&PID_C539` | HID++ 2.0，特性 `0x1001`（电压） | **可读**：`0E CB` → 3787 mV → 57% |
| 西伯利亚 K02BS（2.4G） | 接收器 `USB\VID_10D6&PID_4801` | 厂商集合 `0xFF90` / `0xFF82`（各 64 字节） | **不可读**：接收器不推送电量（证据见「K02BS 的限制」） |
| 西伯利亚 K02BS（蓝牙） | 经典蓝牙 | Windows Hands-Free AG 节点的电量属性（SetupAPI） | **可读：50%**，与 Windows 蓝牙设备卡片一致 |
| 迈从 K7 V2 Ultra+ | 2.4G 接收器 `3837:1018` | 厂商 HID 设备信息 `0x0900` | 82% 和 83% 两次读数均与 M HUB 一致，放上底座后读到 86% 充电中 |
| 飞智八爪鱼 4（XInput） | 2.4G / USB，`045E:028E` | XInput 使用空间站 4.x 管道，缺失时回退 3.x 本地 UDP；DInput 使用原生 HID | **恢复可读**：2026-11-01 07:24，驱动路径修复后通过 4.x 服务连续三次读到 4/5 档（约 80%）；空间站前端需完全退出，后台保留 |

G703 的电量换算说明：该接收器上的鼠标只暴露 HID++ 电压特性 `0x1001`，不提供 `0x1000`（BATTERY_LEVEL）或 `0x1004`（UNIFIED_BATTERY）。程序对返回的两个字节同时试小端/大端，只接受落在 2800–4600 mV 合理区间的那个（实测 `0E CB` 只有大端 0x0ECB=3787 mV 合理），再按单节锂电放电曲线换算成百分比，并在日志里写明用了哪种字节序与原始字节。**所以 G703 的百分比是电压估算值，不是设备上报的精确百分比。**

G703 充电状态取自 `0x1001` 返回的第三字节：bit 7 表示外部供电，接电时低三位 `0/1/2` 分别表示充电中、已充满、未充电，解析遵循 [Linux HID++ 驱动](https://github.com/torvalds/linux/blob/master/drivers/hid/hid-logitech-hidpp.c) 的 `hidpp20_battery_map_status_voltage`。充电时，托盘默认的 `device` 样式显示琥珀色闪电，`badge` 样式显示琥珀色底上的白色闪电。悬浮提示与菜单显示“充电中”；只有设备明确上报已充满才显示 100% 和绿色填满，其他电压估算最高为 99%。即使电压已达到 4200 mV，也不会提前显示充满。

## 构建

```powershell
pwsh -File build.ps1 build             # debug
pwsh -File build.ps1 build --release   # release
```

本机 `link.exe` 不在 PATH，`build.ps1` 会自动把 MSVC 工具集（`VC\Tools\MSVC\14.51.36231`）与 Windows SDK（`10.0.26100.0`）挂到 `PATH`/`INCLUDE`/`LIB` 后调用 cargo。`build.rs` 使用 SDK 的 `rc.exe` 将原生控制面板编入 exe。

## 不弹控制台窗口

二进制以 **Windows GUI 子系统**编译（`#![windows_subsystem = "windows"]`），所以双击、开机自启都**不会**出现黑色控制台窗口。

- 托盘模式（默认）任何情况下都不创建控制台。
- 命令行模式（`once` / `probe` / `listen` / `vendor-probe` / `k02bs-scan` / `bt-probe` / `icon-preview`）会先复用调用它的终端：如果父进程带有控制台就 `AttachConsole` 附着上去，没有就 `AllocConsole` 自建一个；如果标准输出已经被重定向（例如 `pwsh` 里 `$out = & battery-viewer.exe once` 捕获输出），则保留该重定向句柄，输出照常被捕获。
- 所有输出同时写入 **exe 同目录**下的 `logs\<模式>-<时间戳>.log`（目录不可写时回退到 `%LOCALAPPDATA%\2.4G-battery-viewer\logs`），所以即使窗口没出现，日志依然可查。
- 在 `pwsh` 里 `$out = & battery-viewer.exe once` **抓不到输出**：GUI 子系统程序是分离启动的，PowerShell 不会为它建立重定向管道。要捕获输出请用 `Start-Process -FilePath .\battery-viewer.exe -ArgumentList once -Wait -NoNewWindow -RedirectStandardOutput once.txt`，或直接读 `logs\once-*.log`。

## 图标尺寸

- 托盘图标默认按系统通知区尺寸渲染：先启用 Per-Monitor V2 DPI 感知，再取 `GetSystemMetrics(SM_CXSMICON)`（100% 缩放为 16 px、150% 为 24 px、200% 为 32 px）。
- **尺寸策略（按需求定为「任务栏支持的大小」）**：渲染尺寸恒等于系统通知区格子尺寸（`GetSystemMetrics(SM_CXSMICON)`，配合 Per-Monitor V2 DPI 感知：100% 为 16 px、150% 为 24 px、200% 为 32 px）。原先用于放大源图的 `BATTERY_VIEWER_ICON_SIZE` 已移除——放大的源图只会被系统降采样，实测反而更差。

- **边框固定 1 px（32 px 以上 2 px）**，所以 16 px 格子下方框和圆环都完整可见；这也修掉了实测到的退步——把源图渲染成 256 px 再交给 16 px 格子时，4 px 细边降采样后只剩 0.25 px，方框直接消失、圆环断成虚线（见 `docs/tray-icons-256.png`）。数字用 3×5 点阵：16 px 下两位数按 2 倍点阵（12×10 px）居中，三位数（100%）自动降到 1 倍以留在框内。
- 图标物理变大只能调高系统显示缩放（设置 → 系统 → 显示 → 缩放），或改用自绘浮窗（未实现）。
- **`device` 样式（C 方案内部填充版）就按这个上限绘制**：素材的 16 单位栅格按 `s / 16` 等比缩放到格子边长，所以 100% 缩放是 16 px、150% 是 24 px、200% 是 32 px——系统缩放越高越接近原稿。墨色跟随当前任务栏主题（只读 `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` 的 `SystemUsesLightTheme`，读不到按浅色处理）：浅色任务栏 `#293548`、深色任务栏 `#EDF2FA`；状态色是绿色 ≥50% / 琥珀 20–49% / 红 <20% / 灰未知。鼠标机身与耳机耳罩内部由下向上填充，填充高度就是电量比例；耳机双侧耳罩同步显示同一电量。低电量时轮廓也变红，0% 仍可识别；未知使用内部灰色短横标记。
- `battery-viewer.exe icon-preview docs\icon-preview-sizes.bmp` 会在同一张图里渲染 16/20/24/32/40/48 px 六档（整体 4× 放大便于观察单像素），G703、K02BS 和八爪鱼 4 各含 57% / 35% / 12% / 100% / 0% / 未知 / 99% 充电中 / 无百分比充电中八种演示状态。手柄沿用同一套轮廓、主题配色、低电量红色和内部由下向上填充规则。

## 四套图标样式（`BATTERY_VIEWER_ICON_STYLE`）

所有样式都用 **4×4 超采样 + 盒式降采样** 绘制，边缘是抗锯齿的（圆环、圆角矩形、圆头描边、圆头笔画数字），不再是硬像素。

| 值 | 样式 | 罗技 G703 | 西伯利亚 K02BS | 飞智八爪鱼 4 |
|---|---|---|---|---|
| `badge` | 实心圆角徽章 + 镂空数字 | 圆角方形徽章，白色百分比 | 圆形徽章，白色百分比 | 横向圆角徽章，白色百分比 |
| `ring` | 描边仪表 + 弧长/周长度 | 圆角方框描边，百分比居中 | 圆环描边 + 圆头弧线进度 | 圆角方框描边，百分比居中 |
| `capsule` | 圆角电池胶囊 | 横向胶囊，填充长度 = 电量 | 竖向胶囊，填充高度 = 电量 | 横向胶囊，填充长度 = 电量 |
| `device`（默认） | 设备内填充（C 方案） | 鼠标机身内部随电量由下向上填充 | 两侧耳罩内部同步随电量由下向上填充 | 手柄机身内部随电量由下向上填充 |

```powershell
$env:BATTERY_VIEWER_ICON_STYLE = 'ring'   # badge | ring | capsule | device（不设置时默认 device）
.\target\release\battery-viewer.exe
```

生成四张样式对照图（`style-1-badge.bmp` … `style-4-device.bmp`；16/20/24/32/40/48 px 六档，每张含 57% / 35% / 12% / 100% / 0% / 未知六种演示状态 × 三台设备）：

```powershell
.\target\release\battery-viewer.exe icon-styles docs
```

## 单实例与跨进程互斥

- 托盘是**单实例**。重复启动不会创建第二套图标。如果已隐藏全部图标，再次运行程序会打开已有进程的控制面板。
- G703 的 HID++ 通道**跨进程互斥**（命名互斥量 `Local\2.4G-battery-viewer-hidpp`，最多等 8 秒）：托盘正在轮询时再跑 `once` / `probe`，读取会排队，不会互相偷走应答报文。这一条修的是实测到的假故障——两个进程同时读同一个 HID 集合时，会出现「版本查询有应答、三个电量特性却全部查不到」，并让 57% 假性掉成「未连接」。

## 运行

```powershell
target\release\battery-viewer.exe                 # 托盘模式（默认）
target\release\battery-viewer.exe panel           # 打开控制面板，复用已有托盘进程
target\release\battery-viewer.exe once            # 读一次并打印四台设备
target\release\battery-viewer.exe k7-probe        # 迈从 2.4G 接收器能力、设备信息回包和电量
target\release\battery-viewer.exe apex4-probe     # 飞智接口与电量来源诊断
target\release\battery-viewer.exe probe           # HID++ / 厂商集合能力探测
target\release\battery-viewer.exe listen 30       # 被动监听 K02BS 输入报文（秒）
target\release\battery-viewer.exe vendor-probe    # 向 K02BS 厂商集合发候选帧（受控实验）
target\release\battery-viewer.exe k02bs-scan      # K02BS 全通道诊断（描述符 / Feature / 双集合候选帧应答）
target\release\battery-viewer.exe bt-probe        # 蓝牙侧只读取证（配对表 / devnode 属性存储 / 电量属性键）
target\release\battery-viewer.exe icon-preview docs\icon-preview.bmp
```

托盘行为：

- 默认显示四个设备的电量图标，可在控制面板中分别隐藏。默认 `device` 样式在 G703 和 K7 的鼠标机身、K02BS 的耳罩、八爪鱼 4 的手柄机身内填充电量。悬停可查看设备名和百分比。
- 颜色：≥50% 绿、20–49% 黄、<20% 红、读不到为灰
- 左键单击立即刷新，右键菜单显示四台设备的电量、立即刷新、控制面板和退出
- 后台每 10 秒轮询一次，轮询跑在独立线程，不阻塞消息循环
- 日志：`logs\tray-<时间戳>.log`

## Windows 隐藏了图标怎么办

Windows 11 默认会把新的通知区图标折叠进「隐藏的图标」面板。要固定显示：

- 在设置 → 个性化 → 任务栏 → 其他系统托盘图标中，打开需要常显的设备图标。
- 也可以从任务栏溢出面板把图标拖到任务栏上。

## 迈从 K7 V2 Ultra+ 的 2.4G 电量

`k7-probe`、`once` 和托盘共用同一读取逻辑。在接收器的 `FF01:0001` 集合上通过 `0x4D` 输入、输出报告查询鼠标身份、电量和充电状态。运行时无需 M HUB。协议依据见 [MCHOSE 设备信息报文](https://github.com/HifumiDaisuki01/MchoseBatteryTray/blob/main/PROTOCOL.md)。

本机接收器为 `3837:1018`，HID 产品名为 `MCHOSE K7 V2 Ultra+`，M HUB 型号与之相符。它回报的鼠标身份是 `3837:4026`，因此仅在接收器和产品名同时匹配时接受该身份。对于回报标准型号 `3837:4028` 的设备，程序也识别 `1018` 和 `1014` 接收器。后者尚未经本项目实机验证。

本机关掉鼠标且保留接收器时，回包的载荷变为单字节 `FF`。此时托盘清除百分比，悬浮提示显示“接收器在位，鼠标未就绪”。重新开机后，托盘下一轮读到 83%，充电标记已清除。拔下接收器后，托盘和 `once` 均显示“未连接”。插回并唤醒鼠标后，同一托盘进程自动恢复到 83%。

## 飞智八爪鱼 4 的读取范围

- **日常托盘使用**：完全退出空间站前端（本机点击窗口关闭按钮已验证会退出），保留 `Flydigi Space Station Service` 后台，再运行 `target\release\battery-viewer.exe`。托盘每 10 秒查询服务，点击图标也可立即刷新；无需重启后台。手柄图标的悬浮提示与右键菜单现在会显示电量档位、数据来源或具体失败原因。若重新打开空间站，接口被占用时会提示退出前端；退出后下次轮询自动恢复，不用重启托盘。
- **2026-11-01 07:24 最新复验**：外部修复记录确认 `Xbox360Filter64.sys` 的失效旧路径已修正，当前通信驱动运行正常；空间站 4.2.3.1 的原始应答已出现 `04`。暂时退出空间站前端后，现有 `apex4-probe` 连续三次返回 `k2 connected=true battery_level=Some(4)`，即 **4/5 档、约 80%**。首页与配置页的电池图标都使用服务的 `battery` 字段选择 `Power4` 素材。本次仅验证当前状态快照，未验证充放电变化或重连；此前持续 `00` 的记录属于历史现场，不再代表当前结果。查询后已恢复空间站界面，详见 [恢复读取记录](docs/handoff-apex4-20261101.md#13-驱动路径修复后的空间站-4-电量复验2026-11-01-0724)。
- **XInput 日常读取**：连接空间站 4.x 后台的 `\\.\pipe\fcs.sock`，发送只读 `GetConnectedDevices`（4097）查询，校验 `FDG_PROTOCOL` 帧头、长度和 Protobuf 字段。只接受已连接且型号代码为 `k2` 的八爪鱼 4。4.2.3.1 实测该管道同样只允许一个状态客户端，所以需完全退出空间站界面、保留后台服务；界面占用时会明确显示原因。官方服务继续拥有驱动和处理映射，本工具不接管驱动。
- **空间站 3.x 回退（2026-11-01 新增）**：空间站 4 卸载后 `\\.\pipe\fcs.sock` 随之消失，4.x 查询返回「未找到」时改走空间站 3 后台 `FDGMonitorService` 的本地 UDP。帧格式取自官方 `LibCommon.DataTransCommandBuilder`（反射得到，不是猜包）：key（大端 u16）+ 正文字节数（大端 u16）+ UTF-8 JSON，`key=1` 客户端请求、`key=2` 心跳、`key=3` 事件推送；请求发往 `127.0.0.1:7778`，而服务的发送端固定指向 `127.0.0.1:7777`，所以读取方必须先占用 7777。界面在运行时该端口已被占，程序会明确报「本地通道被占用」而不是静默超时（与 4.x 的 231 属同一类单客户端限制）。
- **3.x 电量语义（重要）**：只读取后台自己算出的 `BatteryPercent`。该值为 `-1`（未就绪）或 `0` 时一律显示未知，并说明 3.x 用的是本工具早已废弃的 `98–114` 旧换算、对设备上报 `0` 必然得到 0；只有落在 1–100 才显示，且明确标注「3.x 旧换算，仅供参考」。这条通路不抢驱动、不发设备命令，也不回填旧百分比。
- **电量含义**：设备提供 0–5 档电量，1–5 档按 20% 步进展示；不是精确到 1% 的百分比。服务的 6 表示充电中，不会被当成 100%；未就绪或缺失的档位显示未知。手柄屏幕电池图标全亮也不能直接推导出精确的 100%。
- **旧固件充电与重连验证**：空间站已升级为 4.2.3.1，手柄当时运行固件 6.8.2.8。充电前通过本地服务读到 4/5 档；放到底座充电时，后台列表不再提供在线手柄，未实测到充电状态 6。取下唤醒、完整关机开机、接收器重新插入后仍上报 `00`，USB 数据线直连也在每秒的原始应答中持续返回 `00`。因此显示未知，不能继续使用充电前的 80% 冒充实时结果。
- **2026-11-01 新固件复验**：空间站界面和本地服务均确认手柄已更新为 6.8.3.7。USB 直连的每秒原始应答仍为 `00`；恢复 2.4G 并完整关机开机后，30 秒内四次服务查询均未提供有效档位。另在临时暂停并恢复官方后台的受控诊断中，直接发送与早期成功样本相同的只读 `A5 10`，三次查询得到两次 `00` 和一次超时。因此有效实时电量仍未恢复，不能仅通过修改托盘的百分比换算解决；当前后台与托盘已恢复运行。
- **后台进程诊断**：重启官方服务时发现，服务报告停止后，旧后台进程仍存活并占用独占驱动通道，造成新后台返回空设备列表。清理已核验安装路径的遗留后台后，单一官方服务恢复识别手柄，但电量仍为 `00`。普通托盘不会自动结束官方后台；成功响应的空设备列表显示“未连接”，与查询超时区分。
- **2026-11-01 原始验证**：`tools/apex4-live-probe.ps1` 通过已安装的飞智过滤驱动发送只读 `A5 10`，两次得到型号 `54`（84）、电量 `04`、无线连接 `00`。本机旧空间站 3.4.3.3 使用 `0x62…0x72` 旧范围将 `04` 裁成 0%，与手柄屏幕不符；这条缓存通路及错误换算均已删除。该原始诊断仅用于旧版 3.x，需管理员权限，期间临时停止旧服务以释放独占端口，并在 `finally` 中恢复；检测到 4.x 后台运行时会拒绝执行。普通托盘轮询不接管驱动。
- **原生 DInput 通路（已实现，尚未本机实测）**：仅查询 `04B4:2412` 的 `MI_02` / `0xFFA0` 集合，发送 `05 EC`，按同一档位协议解析。协议依据为 [Apex 4 实测](https://github.com/uiltonlopes/flydigi-space-station-mac/blob/main/docs/protocol.md)、[档位解析参考](https://github.com/uiltonlopes/flydigi-space-station-mac/blob/main/SpaceStation/App/Views.swift)、[4.x 本地服务接口参考](https://github.com/JKWTCN/BatteryMonitor/blob/master/src/providers/xbox/FlydigiControllerReader.cpp)；实现未复制上述项目代码。
- 普通运行不切换连接模式或接管按键映射，不安装、更新或修改驱动启动配置。蓝牙通路未适配。

## 控制面板、托盘图标与开机自启

右键单击任一设备的托盘图标，选择 **控制面板…**。在 **托盘图标** 中勾选或取消勾选 G703、K02BS、八爪鱼 4 和迈从 K7，即可分别显示或隐藏对应图标。设置立即生效，保存在当前用户的 `%LOCALAPPDATA%\2.4G-battery-viewer\hidden-icons.txt`。隐藏图标后，电量仍会更新，右键菜单仍显示四台设备的读数。

**全部隐藏后**，关闭面板会让程序继续在后台运行。再次双击程序即可重新打开控制面板。若程序已经退出，可运行 `battery-viewer.exe panel` 直接打开面板。点击面板里的 **退出程序** 或托盘菜单里的 **退出** 可结束本次运行。

勾选 **开机自动启动** 后，当前用户下次登录 Windows 时程序会静默运行。取消勾选即可关闭自启。

面板管理当前用户启动文件夹（`shell:startup`）中的 `2.4G Battery Viewer.lnk`，每次打开时读取快捷方式的实际状态。已有同名快捷方式指向当前 exe 且不带参数时，面板会显示已勾选。若同名文件指向其他程序或带有自定义参数，面板会提示冲突并保留原文件。

移动程序前请先取消勾选，移到新位置后再启用。若选择 `target\release` 下的程序，`cargo clean` 会移除启动目标。若曾在 Windows 的“启动应用”中单独禁用该项，还需在系统设置中重新启用。

## K02BS 的限制（如实说明）

**2026-11-01 更新：蓝牙侧已实测读到 50%，与 Windows 蓝牙设备卡片一致；2.4G 接收器的原生电量协议仍未适配。** `read_k02bs()` 优先使用已连接蓝牙设备的系统电量。断开蓝牙或查询失败后，如接收器仍在位，最多保留本次程序运行期间最近读到的电量 30 分钟，并显示 `≈50%`；超时显示“不可读”。

本次修正与新增证据：

- 修正 `HIDP_BUTTON_CAPS` 的 FFI 布局为 Windows SDK 规定的 **72 字节**、usage 联合体偏移 **56**。旧绑定的数组步长错误，导致第二个及以后的按钮能力条目错乱，并可能使原生 API 写出缓冲区范围；已增加 ABI 回归测试。
- `k02bs-scan` 现在会按能力表中的输入 report id 发送标准只读 `GET_REPORT(INPUT)`。本机四个集合都返回 `80 BB 00…`，返回的 report id 与请求的 `0x06` / `0x07` / `0x55` / `0x41` 均不符，已丢弃，不当作电量或有效应答。
- `OutputReportByteLength=64` 而输出 value/button caps 为空，**不能推导出“没有输出报文”**：常量字段不会作为可解析的值/按钮字段列出。下面历史记录中“`0xFF90` 未声明输出，所以写入导致复位”及“`0xFF82` 是唯一合法厂商写路径”的因果判断撤回；该设备确实发生过掉线，但原因不能由空能力数组确定。
- [同类 Actions 接收器的公开实测](https://github.com/Sapd/HeadsetControl/issues/594)具有相同的四集合布局，`0x55` 用于 SiXpand 命令、`0x41` 用于 OTA 数据，`55 00…` 会进入引导模式。这是其他设备的证据，仅作为停止盲猜的依据，不能直接当成 K02BS 的电量协议。
- [官方 XHUB 支持列表](https://www.xiberia.net/h-col-181.html)当前没有 K02BS，不能假设存在可显示其电量的官方软件。只有低电量提示也不足以推导百分比；如果后来找到真实显示电量的软件，再按 `docs/usbpcap-k02bs.md` 抓包。

以下保留历史实测记录；涉及上述两项输出通道判断时，以本节复核为准。

已确认的事实：

1. K02BS 在系统里是 `USB\VID_10D6&PID_4801`（Actions 方案），音频接口为 `MI_01`；HID 只有一个接口 `MI_00`，4 个集合：`0x000C/0x0001`（消费控制）、`0x000B/0x0001`（电话）、`0xFF90/0x0001`、`0xFF82/0x0001`（两个厂商集合，各 64 字节输入/输出）。
2. `HidP_GetCaps` 报 `FeatureReportByteLength = 0`，两个厂商集合都没有 Feature Report；同时本机 hidclass 上 `IOCTL_HID_GET_REPORT_DESCRIPTOR` 对 4 个集合一律返回 `err=1`（ERROR_INVALID_FUNCTION），所以「描述符里也没有 Feature Report」只有 caps 级旁证，缺描述符级证据。
3. 被动监听零报文：`listen 25`（每集合 25 秒，合计 50 秒）与 `k02bs-scan` 的 2 秒/集合窗口，两个厂商集合都没有主动推送过任何数据。
4. 标准电话集合 `0x000B` 不是哑的：`k02bs-scan` 用 report id `0x07` 发出 3 字节帧后收到 `07 00 00 07 01 00`、`07 01 00 07 00 00`、`07 00 00 07 01 00` 三条应答，是话筒/挂机状态回声，不含电量。
5. 厂商集合 `0xFF90` 接受输出报文，但只认 report id `0x55`：`0x00–0xFF` 逐个试写的结果是接受 1 个、被拒 `87` 252 个、`err=1` 3 个（`0x06`/`0x07`/`0x41`）。用 `0x55` 发出第一条全零载荷候选帧后，设备立刻以 `err=1167`（ERROR_DEVICE_NOT_CONNECTED）掉线并重新枚举，`0xFF82` 的通道随之变成 `err=2`；重新插拔后 7 个 PnP 节点全部恢复 `OK`。
6. 目前未发现系统提供的电量通路：没有该耳机的 `Battery` 类节点，HID 集合里也没有 `0x06/0x20`（Battery Strength）标准用法。2026-11-01 只读复核时 USB、HID、音频节点全部正常，没有发现已配对的 K02BS 蓝牙节点。`Win32_Battery` 为空本身不能排除蓝牙电量属性。

USB ETW 实测（2026-10-31，`tools/etw-usb-capture.ps1`，含只读热场 + 单设备重新枚举）：设备描述符 `bcdUSB 0x0200`、类 0/0/0、`bMaxPacketSize0 64`、VID/PID `10D6:4801`、`bcdDevice 0x1505`；配置描述符 `wTotalLength 0x00DC`、**4 个接口**、`bmAttributes 0x80`、`bMaxPower 100 mA`。

- **接口 0 = HID**（class 3、subclass 0、protocol 0），2 个端点：`0x82` 中断 IN **64 B**、`0x03` 中断 OUT **64 B**，`bInterval 1`；HID 描述符 `bcdHID 0x0110`、报告描述符 **231 字节**（`wDescriptorLength 0x00E7`）。四个集合（`0x000C` / `0x000B` / `0xFF90` / `0xFF82`）都在这同一份描述符里，**report ID 空间共享**。
- 接口 1/2/3 = UAC1 音频（AudioControl + AudioStreaming OUT + AudioStreaming IN，ISO 端点）。
- `FeatureReportByteLength = 0` 是 `HidP_GetCaps` **从描述符算出来的**，所以「两个厂商集合没有 Feature 报文」现在是描述符级结论，不再是旁证。

结论：现有证据未找到可用的电量数据，也未证明接收器一定支持私有电量查询。厂商集合的命令含义未知，**盲发已实测会让耳机掉线**。`k02bs-scan` 默认只读，遗留实验写入必须显式设 `K02BS_SCAN_WRITE=1`，不建议使用。**在没有验证数据来源前，程序不会编造电量数字。**

要继续推进，可行的路径：

- 向厂商索取 K02BS 电量查询协议，或先确认某个软件真的可以显示其电量，再用 Wireshark + USBPcap 抓取真实查询帧；目前没有已确认可用的软件；
- 在耳机上按键/切换模式的同时运行 `battery-viewer.exe listen 120`：`k02bs-scan` 已证明静止时零报文，但用户操作时是否推送还没测过；
- 若官方软件本身可用，也可由程序读取其界面/配置文件中的电量（属于间接方案，稳定性取决于官方软件版本）；
- 不建议继续手工猜厂商帧：`0xFF90` 已用 `0x55` 的发包证明盲发会让设备掉线，代价大于收益。

## 蓝牙侧的取证结论（2026-11-01，只读）

已在普通权限的程序中，用 `SetupDiGetDevicePropertyW` 读到电量属性：

- 节点：`BTHENUM\{0000111e-0000-1000-8000-00805f9b34fb}_LOCALMFG&0002\…\50C0F01CEFAB_C00000000`（K02BS Hands-Free AG）。
- 属性：`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`，pid `2`，类型 `DEVPROP_TYPE_BYTE`，原始值 `0x32`，即 **50%**。
- 连接状态：`BluetoothFindFirstDevice` / `BluetoothFindNextDevice` 返回的 `fConnected`，不发起无线搜索。
- 证据：`target/debug/logs/bt-20261101-013243.log`、`target/debug/logs/once-20261101-013312.log`。

此前“没有任何蓝牙电量通道”的判断撤回，原因有两处：节点定位只在服务 UUID 所在层匹配 MAC，漏掉 MAC 位于实例层的 Hands-Free AG 节点；直接读取注册表 `Properties` 被拒绝，不等于设备属性 API 也无法读取。无需接管 RFCOMM 或占用 Windows 的 HFP 服务。

读取规则：仅接受上述属性键的单字节 `0–100`；必须确认蓝牙已连接，才能作为当前读数并刷新内存缓存。Windows 在断开后仍可能保留该属性，程序不会把它重新当作新电量。断开蓝牙或短暂读取失败时，接收器仍在位或蓝牙仍连接才可显示最近读数，标记 `≈`，最多 30 分钟。缓存仅保存在本次进程内；蓝牙已断开时重新启动程序，不会把系统里的历史值当成新值。

2.4G 模式能否同时维持蓝牙电量更新，取决于耳机是否保持蓝牙链路；蓝牙断开后无法靠这条路径持续刷新 2.4G 电量。系统只提供了百分比，充电状态保持未知。

## 0xFF82 厂商通道实测（k02bs-caps / k02bs-query）

`k02bs-caps` 通过 `HidP_GetValueCaps` / `HidP_GetButtonCaps` 读出每个集合可解析的值/按钮字段（不包含常量字段，因此不是完整报文布局；不依赖读取原始报告描述符的 IOCTL）：

| 集合 | 输入 | 输出 | Feature |
|---|---|---|---|
| `0x000C` 消费控制 | 3 B，id `0x06` | 无 | 无 |
| `0x000B` 电话 | 3 B，id `0x07` | 3 B，id `0x07`（usage page `0x0008`，LED 页） | 无 |
| `0xFF90` 厂商 | 64 B，id `0x55`（usage `0x0003`，8 位 × 63） | caps 长度 64 B，无可解析值/按钮字段；不能据此判定无输出 | 无 |
| `0xFF82` 厂商 | 64 B，id `0x41`（usage `0x0003`） | 64 B，id `0x41`（usage `0x0004`） | 无 |

这张表纠正了两条先前判断：

1. `0xFF90` 的输入 id 是 `0x55`，输出能力数组为空，但 `OutputReportByteLength=64`。不能由此认定它没有输出报文，也不能把曾经的掉线归因于“写了未声明的东西”。
2. `0xFF82` 同时有输入与输出值字段 `id=0x41`，这只能证明它具有可解析的输出字段，不能证明它就是电量通道。四个集合 `FeatureReportByteLength` 都为 0。

`k02bs-query`（需 `K02BS_SCAN_WRITE=1`）只在 `0xFF82` 上按 `id=0x41` 发送 12 条候选命令（`0x00`–`0x05`、`0x10`、`0x20`、`0x30`、`0xF0`、`0xF1`、`0xFF`），每条之后读一次同集合输入并检查设备是否还在总线上。实测：12 条全部发出、**0 条应答**，设备始终在位（7 个 PnP 节点全 `OK`，扬声器/麦克风端点正常）。

现状：`0xFF82` 的候选帧没有应答，不能据此确定它是电量通道。要继续实现读取，需要经验证的电量交互抓包（见 `docs/usbpcap-k02bs.md`）或厂商提供的协议。

## 已知限制

- G703 的百分比来自电压估算，满电附近与低电区间的误差会比中段大。
- G703 静止一段时间后会休眠，接收器通道会短暂无应答：程序每次发现跑 2 轮、单次等 900 ms；仍然失败时保留最近一次读数并以 `≈57%` 显示（最长保留 30 分钟），不会在两台设备之间来回跳成「未连接」。
- 托盘启动会做一次自检并写日志：图标绘制尺寸、`NIM_ADD` / `NIM_SETVERSION` 结果、HICON 创建是否成功、以及图标被折叠时的提示。程序不写注册表，固定图标由用户自己在系统设置里打开。
- `vendor-probe`（旧实现）那 9 个候选帧的「零应答」结论**已作废**：旧代码在 `WriteFile` 返回失败时直接跳过，帧从未离开本机，被拒的原因是首字节不是 hidclass 认的 report id。真实写入结果以 `k02bs-scan` 为准。
- `k02bs-scan` 是当前诊断入口：打印 HID caps，尝试读取原始报告描述符，按能力表中的 report id 查询 `GET_REPORT(INPUT)`，丢弃 report id 不匹配的返回；声明了 Feature 时再查询 Feature，并被动监听 2 秒。**默认不发送输出报文**。`K02BS_SCAN_WRITE=1` 会启用遗留试写与候选帧实验，命令含义未验证，不建议使用。
- 如果接收器整体被拔掉，程序会立刻显示「未连接」，不会用旧数据充数。
- 接收器被拔出/重插后，程序会在下一次轮询自动重新发现通道（`[g703] cached HID++ channel stopped answering, rediscovering`）。
- 托盘图标渲染采用 3×5 点阵数字，16 px 下最多两位数；若系统通知区图标尺寸为 32 px（高 DPI），会自动使用 2 倍点阵。

## K02BS 报告检查工具

`tools/dump_k02bs_report.py` 与 `tools/report_dump.py` 共用 DOCX 解析逻辑，可按原顺序导出正文段落及样式、表格、元数据、结构统计、页眉页脚和页面尺寸。图片及正文外部链接只列出清单；修订和批注引用只统计正文 XML 中的数量，不还原修订文本，也不核实报告内容是否正确。

这两个辅助工具需要 Python 3.9+ 和 `python-docx`，独立于 Rust 托盘程序。首次使用时安装工具依赖：

```powershell
python -m pip install -r tools/requirements.txt
python tools/dump_k02bs_report.py "docs/K02BS蓝牙电量接入报告-20261101.docx"
python tools/report_dump.py "docs/K02BS蓝牙电量接入报告-20261101.docx" "target/k02bs-report.txt"
python -B -m unittest discover -s tools -p "test_report_dump.py" -v
```

两个入口均接受 `source [output] [--force]`：省略输出路径时输出 UTF-8 文本，提供路径时直接写入 UTF-8／LF 文件；PowerShell 中查看导出文件可使用 `Get-Content -Encoding utf8`。输出目录须已存在，已有文本文件需显式加 `--force` 才覆盖。输出禁止指向源文件（包括硬链接别名）或其他 `.docx` 文件，源文档保持只读。

## 源码结构

| 文件 | 作用 |
|---|---|
| `src/win.rs` | 手写 Win32 绑定（HID / SetupAPI / 窗口 / 通知区 / GDI） |
| `src/hid.rs` | HID 顶层集合枚举、报告描述符解析、输出报文写入、带超时的输入报文读取 |
| `src/logi.rs` | HID++ 通信（0x11 长报文 + 0x10 短报文），特性/设备名查询 |
| `src/mchose.rs` | 迈从 K7 V2 Ultra+ 的 2.4G HID 查询、身份核对和电量解析 |
| `src/battery.rs` | G703 电量读取（电压→百分比）、K02BS 的存在性检测、蓝牙/2.4G 仲裁与受控探测 |
| `src/bt.rs` | 蓝牙电量：BTHPORT 配对身份、完整 devnode 匹配、SetupAPI 电量属性、蓝牙连接状态与 `bt-probe` 诊断 |
| `src/icon.rs` | 程序绘制托盘图标（32 bpp DIB → HICON） |
| `src/tray.rs` | 通知区窗口、设备图标、右键菜单、10 秒轮询线程 |
| `src/tray_icons.rs` | 设备名称、图标类型与当前用户的图标显示设置 |
| `src/panel.rs` / `src/panel.rc` | 原生控制面板窗口与复选框 |
| `src/startup.rs` | 通过 Windows Shell 管理当前用户的自启快捷方式 |
| `src/preview.rs` | 图标预览图导出（BMP） |
| `src/probe.rs` | 能力探测与被动监听 |
| `src/log.rs` / `src/util.rs` | 日志（stdout + `logs\*.log`）、UTF-16 与十六进制工具 |
