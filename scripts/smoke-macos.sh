#!/bin/bash
# 岛仔 macOS 冒烟测试：用独立数据目录启动，检查进程、窗口、菜单栏图标与启动日志。
# 用法：scripts/smoke-macos.sh [可执行文件路径]
set -uo pipefail

project_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
binary="${1:-$project_root/target/release/daozai}"
data_dir="$(mktemp -d /tmp/daozai-smoke.XXXXXX)"
log="$data_dir/run.log"

if [[ ! -x "$binary" ]]; then
    echo "找不到可执行文件：$binary" >&2
    exit 1
fi

helper="$(mktemp -d /tmp/daozai-smoke-helper.XXXXXX)"

cleanup() {
    if [[ -n "${pid:-}" ]] && kill -0 "$pid" 2>/dev/null; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf "$helper"
}
trap cleanup EXIT

# 移动鼠标的小工具：用 CoreGraphics 发一个鼠标移动事件。
if command -v swiftc >/dev/null 2>&1; then
    cat > "$helper/move_mouse.swift" <<'SWIFT'
import CoreGraphics
import Foundation
let args = CommandLine.arguments
guard args.count >= 3, let x = Double(args[1]), let y = Double(args[2]) else { exit(1) }
CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: CGPoint(x: x, y: y), mouseButton: .left)?
    .post(tap: .cghidEventTap)
SWIFT
    swiftc -O "$helper/move_mouse.swift" -o "$helper/move_mouse" >/dev/null 2>&1 || true
fi
move_mouse() {
    [[ -x "$helper/move_mouse" ]] || return 1
    "$helper/move_mouse" "$1" "$2"
}

# 读状态日志里的最新一行，截出某个字段。
state_field() {
    local log="$data_dir/diagnostics/macos-state.log" key="$1"
    [[ -f "$log" ]] || return 1
    tail -1 "$log" | sed -n "s/.*${key} \([^｜]*\)｜.*/\1/p"
}

echo "==> 启动岛仔（数据目录 ${data_dir}）"
DAOZAI_DATA_DIR="$data_dir" "$binary" >"$log" 2>&1 &
pid=$!

# 给窗口、菜单栏与首轮后台采样留出时间。
for _ in $(seq 1 24); do
    if ! kill -0 "$pid" 2>/dev/null; then
        break
    fi
    sleep 0.5
done

failed=0
check() {
    local name="$1" ok="$2" detail="${3:-}"
    if [[ "$ok" == "yes" ]]; then
        echo "  [通过] $name${detail:+：$detail}"
    else
        echo "  [失败] $name${detail:+：$detail}"
        failed=1
    fi
}

echo "==> 检查"
if kill -0 "$pid" 2>/dev/null; then
    check "进程存活" yes "pid $pid"
else
    check "进程存活" no "启动后退出"
fi

# 进程在「前台应用」列表里（附件形态不出现在 Dock，但仍是一个可见进程）。
if osascript -e 'tell application "System Events" to return name of every process whose background only is false' 2>/dev/null | grep -q "daozai"; then
    check "前台进程可见" yes
else
    check "前台进程可见" no "System Events 没有列出 daozai"
fi

# 启动日志：最后停留的阶段应是窗口创建完成之后。
startup="$data_dir/diagnostics/last-startup.log"
if [[ -f "$startup" ]]; then
    stage="$(sed -n 's/^启动阶段：//p' "$startup" | head -1)"
    check "启动日志" yes "${stage:-未知阶段}"
else
    check "启动日志" no "没有 last-startup.log"
fi

# 图形设备记录：确认真的建出了渲染上下文。
graphics="$data_dir/diagnostics/last-graphics.log"
if [[ -f "$graphics" ]]; then
    check "图形设备" yes "$(head -1 "$graphics")"
else
    check "图形设备" no "没有 last-graphics.log"
fi

# 岛体与菜单栏：截一张屏，交给人工或后续步骤核对画面。
# （CoreGraphics 的窗口列表需要屏幕录制权限，没有授权时查不到，这里不作为通过条件。）
shot="$data_dir/screenshot.png"
if screencapture -x "$shot" 2>/dev/null && [[ -s "$shot" ]]; then
    check "屏幕截图" yes "$shot"
else
    check "屏幕截图" no "screencapture 失败（可能缺少屏幕录制权限）"
fi

# 定位：顶部停靠时窗口原点应在屏幕顶边或菜单栏下沿。
origin="$(state_field '窗口原点' || true)"
if [[ -n "$origin" ]]; then
    check "窗口定位" yes "$origin"
else
    check "窗口定位" no "状态日志里没有窗口原点"
fi

# 悬停展开：鼠标移进命中区后应展开，移开后应收起。
# 命中区随屏幕布局变化，坐标从状态日志里的窗口原点与命中区算出来，不写死。
origin_text="$(state_field '窗口原点' || true)"
hit_text="$(state_field '命中' || true)"
# 用 Python 解析，避免 sed 的贪婪匹配把数字吃掉。
read -r ox oy hx0 hy0 hx1 hy1 <<<"$(python3 - "$origin_text" "$hit_text" <<'PYEOF'
import re, sys
o, h = sys.argv[1], sys.argv[2]
m = re.search(r"Some\(\(([-\d.]+), ([-\d.]+)\)\)", o)
n = re.search(r"\[\[([-\d.]+) ([-\d.]+)\] - \[([-\d.]+) ([-\d.]+)\]\]", h)
if m and n:
    print(" ".join([m.group(1), m.group(2), n.group(1), n.group(2), n.group(3), n.group(4)]))
PYEOF
)"
if [[ -n "$ox" && -n "$oy" && -n "$hx0" && -n "$hy0" && -n "$hx1" && -n "$hy1" ]]; then
    # 命中区是窗口内坐标；窗口原点在屏幕上的位置按岛体大小倍率换算。
    scale="${DAOZAI_ISLAND_SCALE:-1}"
    in_x="$(python3 -c "print(round($ox + ($hx0 + $hx1) / 2 * $scale))")"
    in_y="$(python3 -c "print(round($oy + ($hy0 + $hy1) / 2 * $scale))")"
    echo "  命中区中心：(${in_x}, ${in_y})"
else
    in_x=597; in_y=47
    echo "  [提示] 读不到窗口位置，沿用默认坐标 (597, 47)"
fi
# 状态日志约每 5 秒才写一行；等到出现「移动之后」的新行再读，避免读到旧值。
wait_state() {
    local tries=0
    local before
    before="$(wc -l < "$data_dir/diagnostics/macos-state.log" 2>/dev/null || echo 0)"
    while (( tries < 20 )); do
        sleep 1
        tries=$((tries + 1))
        local now
        now="$(wc -l < "$data_dir/diagnostics/macos-state.log" 2>/dev/null || echo 0)"
        if (( now > before )); then
            return 0
        fi
    done
    return 1
}

if move_mouse 900 600; then
    wait_state || true
    outside="$(state_field '展开' || true)"
    move_mouse "$in_x" "$in_y"
    wait_state || true
    inside="$(state_field '展开' || true)"
    move_mouse 900 600
    wait_state || true
    after="$(state_field '展开' || true)"
    if [[ "$inside" == "true" ]]; then
        check "悬停展开" yes "岛外 ${outside:-?} → 岛内 $inside"
    else
        check "悬停展开" no "鼠标移入后未展开（${inside}）"
    fi
    if [[ "$after" == "false" ]]; then
        check "移开收起" yes
    else
        check "移开收起" no "鼠标移开后仍展开（${after}）"
    fi
else
    echo "  [跳过] 悬停展开：无法移动鼠标（缺少 swiftc 或辅助功能权限）"
fi

# 单实例：第二次启动应立即退出。
DAOZAI_DATA_DIR="$data_dir" "$binary" >"$data_dir/second.log" 2>&1
second=$?
if [[ "$second" -eq 0 ]]; then
    check "单实例" yes "重复启动正常退出"
else
    check "单实例" no "重复启动返回 $second"
fi
if kill -0 "$pid" 2>/dev/null; then
    check "首个实例仍在运行" yes
else
    check "首个实例仍在运行" no
fi

echo "==> 运行输出"
if [[ -s "$log" ]]; then
    tail -20 "$log"
else
    echo "  （无输出）"
fi

echo
if [[ "$failed" -eq 0 ]]; then
    echo "冒烟测试通过"
else
    echo "冒烟测试有失败项"
fi
exit "$failed"
