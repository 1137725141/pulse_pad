# PulsePad 开发与维护规范

## 1. 项目概览

PulsePad（`pulse_pad`）是 Ubuntu 与 Apple Silicon macOS 桌面系统监控与速记工具。文中命令均在源码仓库根目录运行，个人 GitHub 仓库为 [1137725141/pulse_pad](https://github.com/1137725141/pulse_pad)。

- `Cargo.toml`、`Cargo.lock` 管理依赖，`build.rs` 编译 Slint UI 并推导默认更新仓库。
- `src/main.rs` 连接窗口、事件与采样，`src/collectors/` 采集指标，`src/collectors/linux/`、`src/collectors/macos/` 实现相同的采样接口，`src/platform/` 负责桌面集成，`src/monitor.rs` 维护监控状态，`src/renderer/` 绘制软件图表。
- `ui/app.slint` 和 `ui/theme.slint` 定义窗口与主题，`ui/components/`、`ui/pages/` 保存组件和页面。`assets/` 保存桌面图标与入口模板。
- 根目录的 `install.sh`、`uninstall.sh` 管理当前用户的桌面安装。`.github/check_desktop.py` 做 X11 桌面回归，`.github/workflows/ci.yml` 和 `.github/workflows/release.yml` 分别负责 CI 和标签发版。

## 2. 正式版、本地调试版与用户数据

| 用途 | 默认路径 | 使用约定 |
| --- | --- | --- |
| 正式使用版 | `~/.local/bin/pulse_pad` | Ubuntu 桌面图标通过 `~/.local/share/applications/pulse_pad.desktop` 启动。仅由用户手动运行 `./install.sh` 或客户端自更新覆盖。 |
| 本地调试版 | `./target/release/pulse_pad` | 开发验收直接启动此文件。Debug 构建在 `target/debug/pulse_pad`，性能验收使用 Release。 |
| 用户数据 | `~/.config/pulse_pad/` | `config.toml` 保存配置，`memos.json` 保存备忘。设置绝对路径 `XDG_CONFIG_HOME` 后，数据位于其 `pulse_pad/` 子目录。 |

macOS 正式版位于 `/Applications/PulsePad.app`，用户数据位于 `~/Library/Application Support/pulse_pad/`，登录项位于 `~/Library/LaunchAgents/com.pulsepad.app.plist`。两端均以绝对路径 `PULSE_PAD_CONFIG_DIR` 优先指定数据目录。正式版和本地版默认使用同一数据目录。自动测试使用临时目录，桌面回归为被测进程单独设置 `XDG_CONFIG_HOME`。

## 3. 技术与性能红线

- 使用 Rust + Slint。Slint 必须保留 `default-features = false`，窗口后端只选 `backend-winit`，渲染器只选 `renderer-software`。保留现有标准库、兼容性与 Winit 访问特性。禁止引入 OpenGL、Vulkan、Skia、FemtoVG 等硬件渲染路径。
- `crates/softbuffer/` 适配 Slint 1.12 的软件画布。Linux 转用固定提交的上游 0.4.6。macOS 在物理尺寸不变时保留上一帧，首帧和尺寸变化必须全绘，禁止改写 Quartz 正在读取的像素。修改画布时对比标准与紧凑档 1x / 2x 的局部重绘和全绘像素，核对 Mac 基准的实际提交、缓冲复用和复制次数。
- Release 内存上限为 50,000,000 字节，目标 15–25 MB。Linux 的 `VmRSS`、macOS 进程的 `ri_phys_footprint` 均须严格低于上限。macOS 同时记录 `ri_resident_size`，用于分析共享驻留页等因素。1 秒刷新时，CPU、Memory 的 Top 10 抽屉在按应用和按进程视图下，单核 CPU 占用均须低于 3%。
- 平台适配通过 `#[cfg(target_os = "...")]` 在编译期选择，平台依赖放入对应的 Cargo target 表。公共 UI、采样调度与历史缓冲复用同一实现。Linux 系统指标直接读取 `/proc`、`/sys`，或使用 `libc::statvfs`、Rust 标准库。采集器禁止派生子进程调用 `ps`、`top`、`df`、`du`、`free`、`sensors` 等命令。macOS 直接使用 Mach、sysctl、libproc、getifaddrs 和 statvfs，采集禁止调用 `vm_stat`、`netstat` 等命令。Apple Silicon 温度保持缺省。
- 不加 GPU 监控、重型数据库或 `tokio` 等重型异步运行时。配置用 `toml`，备忘用 `serde_json`。沿用 `src/config.rs` 的原子写入，在目标文件同目录写临时文件、同步后 `rename`。

## 4. 核心 UI 与功能不变量

- **窗口**共用一套 320 逻辑单位的布局。标准档 100%，紧凑档 85%，设置项 `ui_scale_percent` 实时生效并持久化。只在窗口边界将显示倍率与界面缩放相乘一次。四卡折叠的标准尺寸为 320 × 310，紧凑档约为 272 × 264。窗口默认无边框半透明暗色玻璃。`frameless = true` 驱动 Slint 的 `no-frame`，默认 `always_on_top = true`、`window_opacity = 0.90`。macOS 使用非不透明 NSWindow、透明原生背景、根内容层裁切与整窗不透明度。X11 按合成器能力选择像素 Alpha 或深色底板。两平台使用随仓库分发的字体及中文字形。X11 的 `WM_CLASS` 和 Wayland 的 `app_id` 均为 `pulse_pad`，与桌面入口一致。
- **信息层级**　共用一套暗色玻璃布局，保留三个主页面。常用读数直接显示，搜索、趋势、流量和管理操作按需展开。VPS 详情中的趋势、事件、流量统计与卡片抽屉互斥。
- **顶栏**左侧为「监控｜备忘｜VPS」，依次对应 `Ctrl+1`、`Ctrl+2`、`Ctrl+3`。在设置页点击任一分段直接关闭设置并进入对应页。所有页面的顶栏右侧固定为置顶、设置、关闭三键，顶栏不显示编辑按钮。卡片显隐、排序和网卡过滤在设置页管理。只在顶栏空白区启动原生拖动，拖拽 `TouchArea` 严禁覆盖按钮、开关或卡片。
- **监控**使用互斥手风琴，最多展开一张卡片。CPU / Memory 展示 **Top 10**，不足十项时按实际数量显示，默认按应用合并，可切换单进程视图。CPU 累加组内占用，内存读取 `statm`，按页计算 `Σ max(resident − shared, 0) + max(shared)` 后换算字节。macOS 按最外层 `.app` 分组并累加 physical footprint，APFS 扫描须避开 firmlink 的重复入口。默认仅在对应抽屉展开时遍历 `/proc/[pid]`，收起即取消。监控卡片折线与环形图按窗口缩放系数生成，位图最大为 160 × 84 像素。抽屉显示过去 60 秒峰值，本机按名称搜索在排序截断前筛选，输入不能增加进程扫描次数。备忘和设置页暂停图表生成。
- **Storage `/`** 收起时显示剩余空间与已用百分比环形仪表，禁止添加读写速率和盘温。展开后在后台扫描同文件系统的 **Top 5 一级目录**，用 `MetadataExt::dev()` 校验设备号，跳过挂载点并缓存结果，支持手动刷新。
- **Network** 为每个接口独立保留最近 60 秒的收发历史。自动模式下，候选接口吞吐连续 4 秒高出当前接口 20% 才切换。当前接口消失时立即重选。
- **自动更新**通过 GitHub Releases 检查版本。默认仓库预填 `1137725141/pulse_pad`，保留 `github_repo` 覆盖。更新执行 fail-closed 校验。在可执行文件同目录暂存下载，按同版 `SHA256SUMS.txt` 严格校验 SHA-256，清单缺失、校验失败或下载失败均中止。校验成功后强制保存配置与备忘，原子替换程序，新进程必须通过原生窗口预检，交接单例锁，启动失败时回滚旧文件。Linux 保留 v1.1.0 的 `pulse_pad` 资产及同名校验行。Mac 安装包和独立二进制必须来自同一次 ad-hoc 签名，更新时连同受签名保护的元数据一起替换和回滚。

- **桌面常驻**使用用户私有 Unix Socket 与文件锁，同一数据目录的再次启动只切换可见性。更新重启等待旧实例释放锁。保存物理窗口坐标并按当前屏幕钳制。双击顶栏空白切换标准 320 × 36 的 Mini Pill，缩放沿用单一布局边界。专注和网速预设共用 `mini_metrics`，CPU、已用内存、网速、计时至少保留一项。托盘只能使用原生 NSStatusBar 或纯 Rust D-Bus，缺少宿主时关闭按钮正常退出。
- **结束进程**仅在单进程 Top 10 视图提供，3 秒内二次确认后发送 SIGTERM。PID ≤ 1、自身及启动标识已改变的进程必须拒绝。切换视图和收起抽屉重置确认。
- **备忘**　从任一页面搜索待办、笔记与剪贴板，不落盘搜索词。一次性提醒保存本地日期对应的 Unix 毫秒，完成或删除取消提醒，启动补发到期项。笔记删除后 5 秒内可原样撤销。
- **待办专注**　提醒和专注共用待办时钟入口。时钟、勾选圈与网络流量按钮须在 1x 和 2x 的两档缩放下保持清晰可见，像素测试检查未悬停状态。关联跟随原任务，不能以标题或排序后的位置识别。复用唯一计时器，替换运行中或已暂停的计时前须确认。只有完成工作轮次才计入本项累计和当日总分钟。仅用户明确选择「完成」才勾选，休息不计入。任务完成或移除时停止计时，恢复原 Mini 偏好。
- **隐私遮罩**　设置或窗口内 Ctrl / Cmd + Shift + P 切换，`privacy_mask` 持久化。隐藏备忘、草稿、主机和网络标识、榜单名称、专注标题及通知原文，禁止复制主机地址、编辑主机、结束进程。遮罩和限时暂停任一生效时不得读取剪贴板，两个条件都解除后才恢复，禁止补采。
- **剪贴板**为备忘第 3 个等宽子标签。收藏和临时历史合计最多 25 条，每条最多 8 KiB，总量低于 1 MB，去重并忽略空白及非文本。只有显式收藏、转待办或转笔记才能将正文写入 `memos.json`。清历史保留收藏。暂停记录 10 分钟时停止读取正文，恢复时禁止补采。原生 NSPasteboard/X11 监听、回写与通知禁止调用外部命令。
- **异常预警**在后台摘要采样中维护独立持续时长、恢复回滞和 10 分钟冷却。默认开启，支持设置关闭。隐藏和 Mini Pill 使用原生通知，可见窗口仅短暂高亮，禁止持续重绘。后台禁止生成图表或扫描进程。

### 多主机与监控约束

- 桌面与无头采集共用 `src/collectors/summary.rs`。内存主卡只显示用量和压力，Linux 优先取 PSI，macOS 读取系统原生压力。实际 Swap 和可用的 PSI 仅放在抽屉摘要中。
- CPU、Memory、分接口网络历史按主机隔离，保留最近 60 秒。本机采样独立于页面和异常预警开关。备忘、设置、VPS 和 Mini 模式沿用 1/2/3 秒间隔，隐藏或最小化时改为 5 秒。切页沿用采样时钟和差分基线，仅在本机监控可见时生成本机图表。返回时直接绘制已采集的历史。
- 按刚过去的采样周期判断是否漏采，正常的 5 秒低频采样保持连线。休眠等真实中断后重建 CPU 和网络差分基线。中断前后有效读数相隔超过 4 秒时，1x 与 2x 均断开线段和填充，忽略旧孤点，只标记最新点。桌面回归需覆盖切页期间的真实回环流量和隐藏后恢复。
- 本机网络抽屉用原生接口枚举地址。仅在展开可见时对至多四个配置项执行有超时的 TCP 检查。采集、探针、通知禁止派生外部命令。Mini Pill 内可选预设、输入 1–99 分钟、取消或复位，计时按钮与拖动热区隔离，空闲时不启动计时器。
- 运行时间取系统启动时钟。按主机本地日历累计常用物理网卡字节，避开隧道双计，处理日月切换、重启和计数回退。桌面和无头进程分别定期原子保存 `traffic.json`、`agent-traffic.json`，损坏的文件不得覆盖。远端摘要只增加可选字段，须兼容旧采集端。
- **本机应用流量**　仅本机 Network 抽屉的「今日」「本月」可切换应用上传、下载双榜，各取非零 Top 5。复用桌面采样时钟和本地日历，按连接标识去重并取字节增量，首次建立基线，不从整机总量反推应用。Linux 用 SOCK_DIAG 与桌面应用 cgroup，仅在本机流量榜可见时限时补查未归属的文件描述符。macOS 用 sysctl 和 libproc 定向解析连接所属应用。仅将应用名和汇总计数写入桌面私有账本，禁止持久化连接信息或向 VPS、无头接口暴露榜单。
- **实时网速和七日统计**　实时榜仅限本机，复用同一快照的当前增量，按实际时间计算最近五秒均速。不得将延迟识别的历史字节当成新流量，不增加采样或进程扫描。七日统计含今天，缺日留空。整机账本保留最多 31 个本地日，跨午夜按比例分摊。`daily` 只含主机本地日期及双向字节数，不含应用或连接。
- **VPS 事件与额度**　仅复用已有采样。每台主机最多记录 24 小时内最近 256 次中断、恢复、资源、已确认的路径和额度事件。使用私有原子文件 `vps-history.json` 和规范化地址摘要，禁止写入原始主机标识、凭据及响应。额度默认未配置，每个账期 80% 与 95% 各提醒一次，跨重启去重。按主机日历和所选方向计费，短月截至月末，旧采集端仅支持自然月。告警关闭不屏蔽事件查看。
- `--agent` 必须优先于窗口、单例和桌面初始化。只允许经恒定时间鉴权的 GET 读取摘要和榜单。凭据缺失必须拒绝启动，禁止记录请求头、凭据或原始配置。部署示例见 README 的无头采集和 systemd 用户服务章节，默认仅绑定回环。所有示例使用占位符或回环。
- 独立 VPS 页最多同时展示三台主机，沿用 `[[remote_hosts]]`，旧配置超过三台时保留多余项。本机监控与备忘不嵌入主机列表。资源卡可选 `public_address` 对照公网和内网。公网对照只在概览中连接用户指定的已有服务，状态独立于采集端。
- 内网延迟直接计时摘要请求的 TCP 建连，排除 DNS、TLS 和服务处理时间。双线路和 HTTP 采集只允许回环或私网地址，连接前检查本次解析的全部候选地址。仅单线路兼容显式 HTTPS 网关。采集不走代理、不跟随重定向，资源和令牌严禁向公网探针回退。编辑公网端点保留原令牌，更换采集地址必须重新输入。
- 公网对照与「仅延迟」公网服务根据本次连接的本地接口选择计时方式。通常显示 TCP 建连，识别到代理或隧道时计至同一连接收到首字节，解析地址、建连、等待共用 1.5 秒预算。禁止发送应用数据、读取或解析内容、追加连接、绕过代理或根据延迟猜测节点。已连接但无数据时显示「未响应」，禁止用本地握手时间代替。私网「仅延迟」和本机网络健康灯保留 TCP 建连计时。
- VPS 延迟按主机、线路分别取最近三次成功测量的中位数。失败、目标或计时方式变化、采集路径变化或长时间暂停后重置对应中位数。点延迟展开 5 分钟趋势，按主机和线路限量缓存原始样本及失败，不增加连接。只在可见时生成一张最大 476 × 96 的趋势位图。缺测断线，只有连续样本均确认路径时才标注切换。回归测试覆盖首字节延迟、无数据和关闭、两条线路相互隔离，以及标准和紧凑档的数字与状态点。
- Tailscale 路径只由后台读取本机只读状态套接字，同一轮共享一次查询。仅为精确匹配且当前活跃、在线的节点标注路径，直连和节点中继优先于地区字段。无法确认时回退到通用状态。禁止读取守护进程凭据、记录原始响应或拉起外部命令。
- `src/remote/setup.sh` 仅供用户从接入指南复制到自己的服务器执行。桌面客户端不能代为执行。命令只绑定本机 Tailscale IPv4，下载必须校验 SHA-256，保留已有令牌。普通账号使用 systemd 用户服务和 linger，root 使用系统服务，均需确认开机自启、异常恢复配置及私网监听。安装回归仅使用临时目录和模拟服务。
- **采集端升级**　仅在成功获取缺字段的资源摘要后提供更新指引，区分等待、离线与无可统计网卡。常驻安装和升级为独立操作。正式版更新命令以及本地构建助手 `scripts/update_vps_agent.sh` 仅由用户在终端执行，客户端只复制命令。保留原配置、凭据和账本。校验 SHA-256 及 `--agent --capabilities` 后才能替换，重启或私网监听检查失败须回退。测试只使用模拟 SSH、systemd 和临时数据。
- 远端请求放在后台，有超时、并发上限与过期响应检查。仅活动主机拉取已展开的榜单。默认启用 `vps_background`，后台资源主机（含隐藏窗口）每隔至少 30 秒只请求摘要。关闭后台守护或暂停主机后不得继续发起相应请求。暂停不计故障。主线路连续失败 3 次即记录中断，首次成功记录恢复。开启「异常预警」时，每台主机默认连续中断满 30 分钟才发一次桌面提醒，可选 5/15/30/60 分钟、仅记录、恢复通知及本地时间 22:00–07:00 免打扰，中途连通即重新计时。仅对已提醒的中断，在连续恢复满 1 分钟后通知一次，短暂重连合并为同一次异常。CPU 持续 1 分钟超过 90%、磁盘使用超过 90% 分别提醒，受异常预警总开关、回滞与冷却控制。远端严格只读，界面与 Rust 回调均拒绝结束进程。测试限本机回环与临时凭据。

### 常驻与历史数据

- 高负载快照是收起时进程扫描的唯一例外，默认关闭。用户启用且可见、未遮罩时 CPU 连续 10 秒超过 90% 才允许一次双采样，间隔 1 秒，冷却 10 分钟。最近 5 次只放内存。隐藏、遮罩或关闭选项中止采样。磁盘趋势复用已采集的可用空间和手动扫描结果，私有账本只存 8 个日期基线和上次目录榜。
- 线路质量复用主线路样本，按小时保存最多 24 桶。每台主机的通知策略独立，静音仍记录事件。Mini 点击跳转与双击和拖动互斥。吸附与侧边隐藏遵循设置，收起坐标不得写入布局历史。
- 临时剪贴板历史可选退出清除或 10/60 分钟清除，收藏除外。窗口内 Ctrl/Cmd+T、Ctrl/Cmd+N 遵守遮罩和编辑保存规则。重复提醒按本地日历跳过遗漏周期。专注统计只累计已完成工作轮次。新增文案使用随包字体，测试检查界面汉字覆盖。
- 8 小时检测由维护者按需独立运行，见 README 与 .github/check_stability.py。日常推送和发版沿用原有双端门禁。

## 5. 每次代码修改后的自动验证门禁

完成优化或功能改动后，按顺序自动执行以下四步。编译与测试串行安排，默认沿用 CI 的两个 Cargo 构建作业，编译、链接和单测总内存控制在 10 GB 以内。

1. **全量离线测试。** 在仓库根目录、依赖已缓存的环境执行 `cargo test -- --test-threads=1` 的锁定离线形式。所有测试均须通过，绝不读写真实的 `~/.config/pulse_pad/`。

   ```bash
   (
     set -eu
     test_config=$(mktemp -d)
     trap 'rm -rf -- "$test_config"' EXIT
     PULSE_PAD_CONFIG_DIR="$test_config/pulse_pad" XDG_CONFIG_HOME="$test_config" cargo test --locked --offline -j 2 -- --test-threads=1
   )
   ```

2. **更新本地可执行文件。** 测试通过后自动执行 `cargo build --release`，使用 `cargo build --release --locked --offline -j 2 --target-dir target` 即可固定产出位置。要求零错误、零编译警告，并检查 `test -x target/release/pulse_pad`。
3. **安装回归与性能抽检。** 修改 VPS 接入流程后在 Ubuntu 运行 `python3 .github/check_vps_setup.py`。改动涉及采集、渲染循环或 UI 布局时，运行 `xvfb-run -a -s "-screen 0 800x800x24 -dpi 96" python3 .github/check_desktop.py`。该脚本实测单核占用与进程内存。分别展开 CPU、Memory 的按应用和按进程视图，以及本机 Network 的应用流量双榜和实时网速榜，在 1 秒刷新下连续采样 60 秒，用 `/proc/<pid>/stat` 的用户态、内核态时钟增量换算单核占用，用 `/proc/<pid>/status` 读取 `VmRSS`。记录环境与结果并核对第 3 章红线。
4. **清理现场。** 结束测试启动的进程，临时脚本放在系统临时目录。仓库根目录不得残留临时脚本或机器专用的 `.cargo/` 工具链配置，`target/` 继续由 Git 忽略。

推送至 main 或 PR 后，`.github/workflows/ci.yml` 在 `ubuntu-latest`、`macos-latest`（校验 arm64）上分别执行锁定依赖的全量测试与 Release 构建。Mac 作业还要验证原生采样、用 `scripts/package_macos_app.sh` 生成并验证签名、演练已打包应用的更新与回滚。Ubuntu 本地通过的纯算法测试和依赖树检查须与原生 Mac 验证结果分别汇报。macOS CI 在隔离配置中运行 `cargo bench --locked --offline --bench macos_resources`，用独立 Release 配置进程驱动 2x AppKit 窗口。先检查缩放、透明度及紧接着展开抽屉时的 footprint，再从新进程测 CPU 和 Memory 的四种视图，以及本机 Network 的应用流量双榜和实时网速榜。外观测试核对 85% / 100% 两档的 AppKit 点数与实际像素、圆角裁切、阴影及滑块对原生透明度的影响。抽屉测试核对展开窗口和图表的物理像素宽度。每种展开视图先预热 10 秒，再以 1 秒周期测量至少 61 秒。另用三个独立进程分别测默认监控、Mini 和后台降频状态，执行相同的内存、净增长及单核 CPU 门禁。用同一份 libproc V4 快照分别记录 physical footprint 和原始 RSS 的起值、末值、峰值与有符号增量。预热和测量期的 footprint 采样峰值均须低于 50,000,000 字节，稳定期 footprint 净增长须 ≤ 512 KiB，单核 CPU 须 < 3%。六种展开状态与三种常驻状态均须输出并通过。

## 6. Git 身份、推送 main、双端 CI 与发版权限

修改前先在本仓库检查 `git status --short --branch`。**每次提交前**必须在实际提交所在的检出中检查本地配置及 Git 生效的作者、提交者身份。下列检查任一失败，立即停止提交。禁止使用公司邮箱，不得以全局配置替代本地校验。

```bash
(
  set -eu
  test "$(git branch --show-current)" = main
  test "$(git config --local --get-all user.name)" = 1137725141
  test "$(git config --local --get-all user.email)" = 81205153+1137725141@users.noreply.github.com
  for ident in GIT_AUTHOR_IDENT GIT_COMMITTER_IDENT; do
    actual=$(git var "$ident")
    test "${actual%> *}>" = '1137725141 <81205153+1137725141@users.noreply.github.com>'
  done
)
```

1. **在原仓库提交并推送。** 第 5 节门禁与上述身份校验通过后，执行 `git add -- <本次改动路径>`，检查 `git diff --cached --check` 与 `git diff --cached`。按第 8 节扫描暂存内容和拟用提交信息，通过后按 Conventional Commits 在 `main` 提交，记录 `git rev-parse HEAD`，再执行 `git push origin main`。
2. **沙箱审批。** 在 `workspace-write` + `on-request` 下，若 `.git` 只读或网络隔离阻止暂存、提交、推送或查询 CI，直接为对应命令申请沙箱外执行权限。用户放行后在原仓库继续。审批被拒或当前策略无法弹出审批时，报告具体命令、原因和已完成步骤，保留工作区供恢复执行。
3. **自动跟踪 Desktop CI。** 推送后用 `gh run list -R 1137725141/pulse_pad --workflow ci.yml --branch main --commit <SHA> --event push --json databaseId,status,conclusion` 定位本次提交。用 `gh run watch <id> -R 1137725141/pulse_pad --exit-status` 等待两个任务结束，核对 head SHA 及 Ubuntu、macOS 两个 verify 任务均为 success。旧版 gh 缺少过滤参数时，用 Actions REST API 按工作流、分支、事件与完整 SHA 精确匹配，再 watch 对应运行。
4. **自动修复上限。** 任一端失败即执行 `gh run view <id> -R 1137725141/pulse_pad --log-failed`，依据日志修复，再执行全套本地门禁、身份校验、暂存扫描、提交、推送和盯盘。单次任务最多自动修复重试三轮。三轮后仍失败，停止并报告失败的 SHA、运行、步骤、根因和未验证项。禁止通过放宽性能门限或跳过检查取得绿灯。

**按当次指令发版。** 日常任务只推送 main。仅当用户在当前对话明确授权发布新版本时，在 main 的双端 Desktop CI 全绿后自动执行以下步骤：

1. 确认目标版本、标签可用且远端 main 对应已验证的提交。升级 `Cargo.toml` 中的包版本，运行 `cargo update --offline -p pulse_pad` 并核对锁文件差异。
2. 执行本地测试、Release 构建、身份校验与第 8 节的暂存文件及提交信息扫描。提交 `chore: release vX.Y.Z`，推送 main。按发布提交的 SHA 核验双端 CI。
3. 在通过验证的发布提交上执行 `git tag vX.Y.Z` 和 `git push origin vX.Y.Z`。按标签和 SHA 找到 release.yml 的 **Publish desktop release**，用 `gh run watch <id> -R 1137725141/pulse_pad --exit-status` 等待完成。
4. 用 `gh release view vX.Y.Z -R 1137725141/pulse_pad` 核对发布状态、Mac 安装包、Mac 更新二进制、Linux 新旧资产和 `SHA256SUMS.txt`。报告 Release 链接与校验结果。

禁止强推、移动已发布的标签、绕过 `scripts/check_public.py` 或 `.githooks/commit-msg`，禁止运行 `./install.sh` 覆盖宿主机的正式版。

## 7. 交付汇报模板

每次交付按以下四项汇报，末尾直接给出能复制运行的本地调试命令。

1. **改动**　说明行为变化，列出本次修改的文件。
2. **验证**　给出 `cargo test` 通过数、`cargo build --release` 状态及警告情况，适用时列出测量条件、VmRSS、单核 CPU 和超限项。
3. **提交与 CI**　给出提交哈希、`origin/main` 推送结果、当前分支和工作区状态。附上与推送 SHA 对应的 Actions 运行链接，分别列出 Ubuntu 和 macOS 任务结论。有阻塞时写明最后核实的步骤及待验证项。
4. **本地运行**　提醒用户先验证调试效果，由用户自行安装桌面图标版。已授权发版时附标签、发布运行、附件和客户端更新结果。以下两种启动方式任选其一。

**前台运行**

```bash
./target/release/pulse_pad
```

**后台运行并查看内存**

```bash
{
  ./target/release/pulse_pad &
  pulse_pad_pid=$!
  sleep 2
  grep -E '^(Name|VmRSS|Threads):' "/proc/$pulse_pad_pid/status"
}
```

## 8. 公开仓库安全与敏感信息禁令

下列规定适用于所有文件、测试夹具、二进制资源和提交信息。

- 严禁写入 API Key、访问令牌、密码、会话 Cookie、SSH 密钥、证书或环境凭据文件。CI 通过 GitHub 提供的凭据引用获取权限。
- 严禁写入真实机器或服务器的 IP、代理端点、主机名、SSH 别名、内网域名、公司邮箱、内部仓库地址及内部项目代号。举例使用 `<company_domain>` 等占位符。
- 严禁写入本机用户名和带有个人目录的绝对路径。文档及调试命令从仓库根目录使用相对路径。需要绝对路径的系统接口和测试在运行时构造。
- 用户真实的配置、待办、笔记、收藏与流量统计只存于运行时数据目录。测试在临时目录中生成合成数据。私有配置、密钥文件与构建产物由 `.gitignore` 排除。

**每次提交均须通过暂存区与提交信息扫描。** 在新检出中运行 `git config --local core.hooksPath .githooks` 启用随仓库提供的 `commit-msg` 钩子。已有自定义钩子的检出应在其 `commit-msg` 中调用同一检查。钩子从 `git diff --cached` 枚举变更，并从索引读取即将提交的完整文件，检查新增或修改的文件名、内容和 Git 提供的最终提交信息。手动运行相同检查的命令如下，先将 `message_file` 设为拟用提交信息文件的路径。

```sh
python3 scripts/check_public.py --message-file "$message_file"
```

维护者可用 `PULSE_PAD_PRIVATE_TERMS_FILE` 指向仓库外的本地禁用词表（每行一个私有域名、别名或代号）。命中、读取失败或无法运行检查时，立即中止提交。输出仅包含位置与类别。核对命中后修正内容并重新暂存、复检，禁止跳过钩子。发现历史命中时仅报告提交哈希、相对路径和类别，凭据轮换与历史清理由用户决定。
