# Slurm Dashboard

用 Ratatui 在一个终端里查看 Slurm 分区、排队原因、正在运行的作业，以及各分区已经分配的 CPU 和 GPU。

## 启动

在本机 Rust 环境中安装并启动：

```sh
cargo install --path . --locked
slurm-dashboard
```

默认先在本机的 Bash 登录环境中查找 Slurm 命令。本机缺少命令时，使用 OpenSSH 别名 `orion`。标题栏显示实际连接方式和查询身份。可以显式指定数据源：

```sh
slurm-dashboard --local
slurm-dashboard --ssh orion
```

SSH 模式在本机渲染界面，沿用 OpenSSH 配置、代理和密钥。目标主机需有 Bash、`sinfo`、`scontrol` 和 `squeue`，并支持非交互 SSH 认证。首次使用可运行 `ssh orion` 确认目标主机和身份。在 Orion 上，采集脚本会按需加载 `slurm/slurm/23.02.8`。

已部署到 Orion 项目 scratch 的 Linux x86_64 版本可以直接运行：

```sh
ssh -t orion /path/to/project/slurm-dashboard/slurm-dashboard
```

## 操作

| 按键 | 功能 |
| --- | --- |
| ← / h，→ / l | 切换上一个、下一个区域 |
| Tab / Shift-Tab | 向前、向后切换区域 |
| ↑ / k，↓ / j | 选择行，在详情中滚动 |
| Enter / Esc | 查看详情、返回 |
| p | 打开分区选择器，↑/↓ 或 k/j 移动，Enter 应用，Esc 返回。选择 All partitions 恢复全部 |
| 空格（分区表） | 按当前行筛选作业，再按一次取消 |
| / | 按工作目录片段即时筛选排队和运行作业 |
| Enter / Esc（搜索中） | 应用筛选、清除筛选；应用后按 Esc 也可清除 |
| r | 立即刷新 |
| q / Ctrl-C | 退出；搜索输入时使用 Ctrl-C 退出 |

分区选择同时作用于两张作业表，可以叠加工作目录筛选；顶部显示当前分区。申请多个分区的作业会出现在每个对应分区中。

例如按 `/` 后输入 `/projects/example/` 并按 Enter，可以在该目录对应的作业中继续导航。搜索期间字母键均作为文本输入。小终端可通过切换区域查看完整列表，选中一行后按 Enter 查看完整字段。

## 数据含义

- 分区表的 CPU 和 GPU 列显示已分配数、总数和分配百分比。节点列 A/I/O 对应 `sinfo %F` 的已分配、空闲和其他节点数。GPU 总量和已分配量来自节点的 `CfgTRES` 和 `AllocTRES`。多个分区可能共享同一批节点，因此各行的容量不能直接相加。
- 作业表按目标登录身份查询 `squeue --me`。Pending 的 Est. start 显示调度器给出的预计开始时间（集群时间），会随调度更新。Slurm 尚未给出时间时显示 No estimate。Pending 列出排队记录，Running & other 保留其余活动状态。计数按可见队列记录统计，数组沿用 Slurm 的合并显示。详情中的 WorkDir 来自 Slurm 记录的工作目录。
- 启动时立即查询，随后每 30 秒刷新。查询期间可继续导航。失败时状态栏显示错误，并保留上次成功的快照。单次采集超时为 25 秒。

## 开发与验证

```sh
cargo run -- --ssh orion
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```
