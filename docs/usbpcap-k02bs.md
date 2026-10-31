# K02BS 私有协议抓包（USBPcap）

目标：在**已确认某个软件确实能显示 K02BS 电量**的前提下，抓到西伯利亚 K02BS（`USB\VID_10D6&PID_4801`）查询电量时真实发出的 HID 报文，据此解析出电量字段。

2026-11-01 复核：尚未找到这样的软件，官方 XHUB 支持列表也没有 K02BS；以下是条件满足后的抓包流程，不能把安装官方软件当成已经可行的电量方案。仅抓接收器空闲流量或发送未知厂商命令，不能产生已验证的电量协议。

抓包只旁路观测总线，不向设备写任何字节，也不会改变驱动栈。**不要用那个来源不明的 `USB Gaming Headset_Setup` 安装器**（C-Media 公版包，与本机 Actions 方案无关）。

## 1. 安装

- Wireshark（含 USBPcap 组件）：<https://www.wireshark.org/download.html>
  安装时勾选 **Install USBPcap**（默认安装路径 `C:\Program Files\USBPcap`）。
- 若已装 Wireshark 但缺 USBPcap：单独装 <https://desowin.org/usbpcap/>。

装完确认：

```powershell
Test-Path 'C:\Program Files\Wireshark\tshark.exe'
Test-Path 'C:\Program Files\USBPcap\USBPcapCMD.exe'
Get-Service USBPcap -ErrorAction SilentlyContinue | Select-Object Name,Status,StartType
```

## 1.5 本机当前安装状态（2026-10-31 实测）

| 项目 | 状态 |
|---|---|
| `C:\Program Files\Wireshark\tshark.exe` | 已装，4.6.9（签名 Valid · Wireshark Foundation） |
| `C:\Program Files\USBPcap\USBPcapCMD.exe` | 已装，1.5.4.0（签名 Valid · Tomasz Moń） |
| `C:\Windows\System32\drivers\USBPcap.sys` | 已装，签名 Valid，版本 1.5.4.0 |
| USB 类过滤器 | `HKLM\SYSTEM\CurrentControlSet\Control\Class\{36fc9e60-c465-11cf-8056-444553540000}` 的 `UpperFilters=USBPcap` 已写入 |
| 服务 `USBPcap` | `Start=1`（开机加载）、`ErrorControl=0`（加载失败也不拖住开机）、`sc query` 为 RUNNING |
| `C:\Program Files\Wireshark\extcap\USBPcapCMD.exe` | 已复制，让 Wireshark GUI 也能列出 USBPcap 接口 |
| `\\.\USBPcap1..6` | **仍不存在** |

类过滤器只在 USB 主机控制器设备启动时附着；手动 `sc start` 只把驱动模块放进内存，不会挂到已在运行的 `ROOT_HUB30` 上。所以**装完必须重启一次**，`\\.\USBPcapN` 才会出现。

不需要 Npcap：`USBPcapCMD.exe` 自己写 `.pcap` 文件，分析用 `tshark -r` 读文件；`wpcap.dll` 只影响 tshark 的实时抓包，与本流程无关。

回退（管理员执行）：

```powershell
sc.exe config USBPcap start= demand errorcontrol= normal
reg.exe delete "HKLM\SYSTEM\CurrentControlSet\Control\Class\{36fc9e60-c465-11cf-8056-444553540000}" /v UpperFilters /f
Remove-Item 'C:\Program Files\Wireshark\extcap\USBPcapCMD.exe' -Force
```

第二条会清空 USB 类过滤链，之后还想用 USBPcap 就别执行；`C:\Program Files\USBPcap\Uninstall.exe` 可完整卸载。

## 1.6 免重启备用方案：Windows USB ETW

USBPcap 是 USB 设备类的上层过滤器，只在 USB 主机控制器设备启动时附着，所以装完必须重启。不想为抓包中断工作时，可以先用 Windows 自带的 USB ETW：

```powershell
# 需要管理员（会弹 UAC）
Start-Process pwsh -Verb RunAs -ArgumentList '-NoProfile','-File','tools\etw-usb-capture.ps1','-Seconds','25'
```

脚本做的事：`logman create trace` → 对每个提供程序执行一次 `logman update trace -p` → `logman start -n` → **在录的窗口里跑一次只读的 `k02bs-scan`**（保证捕获含这台设备的报文）→ `logman stop -n` + `delete` → `tracerpt` 转 CSV → 打印事件名直方图、含 `10d6`/`K02BS` 的行、转移类事件样本。产物落在 `captures\usb-<时间戳>.etl` 与 `.csv`。

两个实测踩到的坑：

1. **`logman` 不接受一次 `start` 里给多个 `-p`**：实测报「参数 p 定义的次数过多」×7 + 「参数错误」，会话根本没建起来（`stop` 随后报「找不到数据收集器集」）。必须 `create trace` → 逐提供程序 `update trace -p` → `start -n`。
2. **关键字决定有没有载荷**：`(Default,FullDataBusTrace)` 才会记录 URB 数据字节，只有 `Default` 时抓到的 ETL 里没有任何报文内容。脚本在关键字形式被拒时会自动回退为无关键字重试，并在日志里注明「payload bytes may be missing」。

提供程序实测全部在位（`logman query providers`）：`USB-USBXHCI {30E1D284-5D88-459C-83FD-6345B39B19EC}`、`USB-UCX {36DA592D-E43A-4E28-AF6F-4BC57C5A11E8}`、`USB-USBHUB3 {AC52AD17-CC01-4F85-8DF5-4DCE4333C99B}`、`USB-USBPORT {C88A4EF5-D048-4013-9408-E04B7DB2814A}`、`USB-USBHUB {7426A56B-E2D5-4B30-BDEF-B31815C1A74A}`。

限制：ETW 记录的是 URB 层（FDO↔PDO），比 USBPcap 更抽象；用它定位「有没有报文、大致长什么样」够用，最终确认帧格式仍以 USBPcap 抓到的原始报文为准。

## 2. 选对接口

Wireshark 里会出现 `USBPcap1`、`USBPcap2` … 每个对应一个 USB 根集线器。**拔插一次耳机**，看哪个接口有数据在跳——那就是它。

也可以命令行列出：

```powershell
& 'C:\Program Files\USBPcap\USBPcapCMD.exe' --devices
```

## 3. 抓包

1. 开始抓包（接口选上一步确认的 `USBPcapN`）。
2. 显示过滤器填：`usb.idVendor == 0x10d6`
3. 按顺序做这些动作，每步之间停 2–3 秒：
   - 拔掉耳机接收器，重新插上；
   - 打开西伯利亚官方软件，进入显示电量的界面；
   - **在耳机上按按键**，每次按完停 2–3 秒。K02BS 的实际按键布局（用户确认，2026-11-01）：
     - **音量 = 耳罩上的滚轮**（旋转，不是按键）；
     - **切换 2.4G ↔ 蓝牙 = 双击电源键**（没有独立的 7.1 / EQ 循环键）；
     - 单击电源键、长按电源键（开关机）、麦克风静音键（若有）也各按一次。
   - 注意：脚本必须开成**可见**窗口并带倒计时（见 `tools/k02bs-capture-session.ps1`）。早前用隐藏控制台起跟踪，用户看不见窗口、不知道该在哪 90 秒内按键，得到的「零报文」不能当证据。
   - 等电量数字在软件里刷新一次；
   - 关闭软件。
4. 停止抓包，另存为 `captures\k02bs-<日期>-<场景>.pcapng`（建议放在本仓库 `captures\` 目录）。

## 3.5 一条命令抓包（脚本）

装好并重启之后，直接跑仓库里的脚本：它会自动挑出真有 `0x10D6` 流量的那个 USBPcap 接口、抓指定秒数、并立刻打印三类报文。

```powershell
pwsh -NoProfile -File .\tools\capture-k02bs.ps1 -Seconds 90
# 也可以显式指定接口，跳过自动探测
pwsh -NoProfile -File .\tools\capture-k02bs.ps1 -Seconds 90 -Device USBPcap2
```

抓包前把接收器直插主板后置 USB 口，跳过 `05E3:0608` 那个复用集线器。

## 4. 一键抽取报文

```powershell
# 0x10D6 的全部帧，按时间排序
& 'C:\Program Files\Wireshark\tshark.exe' -r .\captures\k02bs-20261031.pcapng `
  -Y 'usb.idVendor == 0x10d6' `
  -T fields -E separator=, -E quote=d `
  -e frame.number -e frame.time_relative -e usb.src -e usb.dst `
  -e usb.transfer_type -e usb.endpoint_address -e usb.setup.bRequest `
  -e usb.setup.wValue -e usb.setup.wIndex -e usb.setup.wLength `
  -e usb.capdata -e usb.data_fragment
```

只看控制传输（HID 类请求走这里）：

```powershell
& 'C:\Program Files\Wireshark\tshark.exe' -r .\captures\k02bs-20261031.pcapng `
  -Y 'usb.idVendor == 0x10d6 && usb.transfer_type == 0x02' `
  -T fields -E separator=, -E quote=d `
  -e frame.number -e usb.setup.bRequest -e usb.setup.wValue -e usb.setup.wIndex -e usb.capdata
```

只看中断传输（64 字节厂商集合的推送/应答走这里）：

```powershell
& 'C:\Program Files\Wireshark\tshark.exe' -r .\captures\k02bs-20261031.pcapng `
  -Y 'usb.idVendor == 0x10d6 && usb.transfer_type == 0x01' `
  -T fields -E separator=, -E quote=d `
  -e frame.number -e usb.endpoint_address -e usb.capdata
```

## 5. 我要从数据里找什么

- **控制传输**：`bRequest = 0x09`（SET_REPORT）或 `0x01`（GET_REPORT）、`wValue` 高字节 `0x03` 表示 Feature 报文、`wIndex` 是接口号。若出现非标准的类请求（`bRequest` 0x01/0x02 之外的厂商自定义值），那就是私有协议入口。
- **中断传输 OUT**：主机发往设备、载荷 64 字节、首字节是 report id 的帧——这正是我们盲发时缺的那份「正确帧」。
- **中断传输 IN**：设备回包，若某个字节随电量变化（0–100），就是百分比字段；若是两字节 2800–4600 量级，就是电压（mV）。

## 6. 交回什么

任选其一，越全越好：

- `captures\*.pcapng` 文件本身（我可以直接跑 `tshark` 分析）；
- 第 4 节命令的完整文本输出（贴进对话即可）；
- 如果方便，另附一张官方软件电量界面的截图，好把「哪一帧对应哪个数字」对起来。

拿到帧格式后，解析逻辑写进 `src/battery.rs` 的 `read_k02bs()`，托盘图标即可显示真实电量。
