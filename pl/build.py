import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

# 获取脚本所在目录，等同于 PowerShell 的 $PSScriptRoot
SCRIPT_DIR = Path(__file__).resolve().parent

def run_command(command, cwd=None, env=None):
    """
    执行外部命令，捕获输出并处理异常
    """
    try:
        print(f"[CMD] {' '.join(command)}")
        result = subprocess.run(
            command,
            cwd=cwd,
            env=env,
            capture_output=True,
            text=True,
            encoding='utf-8'
        )
        if result.returncode != 0:
            print(f"[ERROR] 命令执行失败 (返回码: {result.returncode})")
            print(f"[STDOUT] {result.stdout}")
            print(f"[STDERR] {result.stderr}")
            raise subprocess.CalledProcessError(result.returncode, command)
        return result
    except FileNotFoundError:
        print(f"[ERROR] 找不到命令: {command[0]}，请检查环境配置。")
        sys.exit(1)

def safe_move(source, destination):
    """
    安全地移动文件，自动创建目标目录
    """
    src_path = Path(source)
    dst_path = Path(destination)

    if not src_path.exists():
        print(f"[WARNING] 源文件不存在，跳过移动: {src_path}")
        return

    dst_path.parent.mkdir(parents=True, exist_ok=True)
    print(f"[MOVE] {src_path} -> {dst_path}")
    shutil.move(str(src_path), str(dst_path))

def invoke_build_step(name, func, fatal=True):
    """
    构建步骤包装器，提供统一的日志输出和异常捕获。
    fatal=True  -> 失败输出 [FAILED]（会被外层脚本判定为构建失败）
    fatal=False -> 失败只输出 [WARNING]（可选步骤，失败不阻断发布）
    """
    print(f"\n>> 开始: {name}")
    try:
        func()
        print(f">> 完成: {name}")
    except Exception as e:
        if fatal:
            print(f"[FAILED] {name} : {e}")
        else:
            print(f"[WARNING] {name} 失败，已跳过 : {e}")


def resolve_cargo_target_dir(root):
    """
    cargo 的 target 目录：
    优先 CARGO_TARGET_DIR，其次 .cargo/config.toml 里的 target-dir，最后 root/target。
    这些值可能是相对路径，需要相对 root 解析。
    """
    configured = os.environ.get("CARGO_TARGET_DIR")
    cfg = root / ".cargo" / "config.toml"
    if not configured and cfg.exists():
        try:
            for line in cfg.read_text(encoding="utf-8").splitlines():
                line = line.split("#", 1)[0].strip()
                if line.startswith("target-dir"):
                    configured = line.split("=", 1)[1].strip().strip('"').strip("'")
                    break
        except Exception as e:
            print(f"[WARNING] 读取 {cfg} 失败: {e}")
    if configured:
        p = Path(configured)
        if not p.is_absolute():
            p = (root / p).resolve()
        return p
    return root / "target"

def load_config():
    """
    读取并解析 build.json 配置文件
    """
    config_path = SCRIPT_DIR / "build.json"
    if not config_path.exists():
        print(f"[ERROR] 找不到配置文件: {config_path}")
        sys.exit(1)

    with open(config_path, 'r', encoding='utf-8') as f:
        return json.load(f)

def main():
    # 解析命令行参数 (模拟 PowerShell 的 param)
    version = 1
    if len(sys.argv) > 1 and sys.argv[1].isdigit():
        version = int(sys.argv[1])

    # 1. 读取配置
    config = load_config()
    paths = config['paths']
    tools = config['tools']
    targets = config['targets']

    # 将路径转换为 Path 对象
    root_path = Path(paths['root'])
    template_path = Path(paths['template'])
    versions_path = Path(paths['versions'])
    output_path = Path(paths['output'])

    # 切换到项目根目录
    os.chdir(root_path)
    _win_root = str(root_path).replace('\\', '/')
    _wsl_root = f'/mnt/{_win_root[0].lower()}{_win_root[2:]}'

    # --- Rust 部分 ---
    def build_rust_windows():
        rust_bin = tools['rust']
        target_dir = resolve_cargo_target_dir(root_path) / "release"
        print(f"[INFO] cargo target dir: {target_dir}")
        main_rs = root_path / "src" / "main.rs"

        # Build 1: Qvm
        if (target_dir / "Quern_cargo.exe").exists():
            (target_dir / "Quern_cargo.exe").unlink()
        for d_file in target_dir.glob("*.d"):
            d_file.unlink()

        main_rs.write_text('include!("qvm/main.rs");', encoding='utf-8')
        print(f"[INFO] main.rs 内容: {main_rs.read_text(encoding='utf-8')}")
        print("[INFO] Removed cache files of last build")

        run_command([rust_bin, "build", "--release"])
        safe_move(target_dir / "Quern_cargo.exe", template_path / "Windows" / "Qvm.exe")

        # Build 2: Quern
        print("[INFO] Switching to Quern Launcher build target...")
        main_rs.write_text('include!("logger/main.rs");', encoding='utf-8')
        print(f"[INFO] main.rs 内容: {main_rs.read_text(encoding='utf-8')}")

        if (target_dir / "Quern_cargo.exe").exists():
            (target_dir / "Quern_cargo.exe").unlink()
        for d_file in target_dir.glob("*.d"):
            d_file.unlink()
        print("[INFO] Removed cache files of Qvm")

        run_command([rust_bin, "build", "--release"])
        safe_move(target_dir / "Quern_cargo.exe", template_path / "Windows" / "Quern.exe")

    def build_rust_linux():
        target_dir = resolve_cargo_target_dir(root_path) / "release"
        # 转换 Windows 路径到 WSL 路径，例如 I:\Quern\QuernProj\target\release -> /mnt/i/Quern/QuernProj/target/release
        win_path = str(target_dir).replace("\\", "/")
        wsl_target_dir = f"/mnt/{win_path[0].lower()}{win_path[2:]}"
        print(f"[INFO] wsl cargo target dir: {wsl_target_dir}")
        main_rs = root_path / "src" / "main.rs"

        # cargo 装在 ~/.cargo/bin，只有 login shell 才有这个 PATH，
        # 所以必须用 `bash -lc` 而不是直接 `wsl cargo ...`
        win_root = str(root_path).replace("\\", "/")
        wsl_root = f"/mnt/{win_root[0].lower()}{win_root[2:]}"

        def wsl_clean():
            run_command(["wsl", "bash", "-lc",
                         f'mkdir -p "{wsl_target_dir}" && rm -f "{wsl_target_dir}/Quern_cargo" '
                         f'&& find "{wsl_target_dir}" -name "*.d" -delete'])

        def wsl_cargo_build():
            run_command(["wsl", "bash", "-lc",
                         f'cd "{wsl_root}" && cargo build --release'])

        # Build 1: Qvm（Linux 产物没有 .exe 后缀）
        wsl_clean()
        main_rs.write_text('include!("qvm/main.rs");', encoding='utf-8')
        print("[INFO] Building Qvm (Linux)...")
        wsl_cargo_build()
        safe_move(target_dir / "Quern_cargo", template_path / "Linux" / "Qvm")

        # Build 2: Quern（Launcher）
        print("[INFO] Switching to Quern Launcher build target...")
        wsl_clean()
        main_rs.write_text('include!("logger/main.rs");', encoding='utf-8')
        print("[INFO] Building Quern Launcher (Linux)...")
        wsl_cargo_build()
        safe_move(target_dir / "Quern_cargo", template_path / "Linux" / "Quern")

    if targets.get('rust_windows'):
        invoke_build_step("Rust (Windows) Quern Launcher & Qvm", build_rust_windows)

    if targets.get('rust_linux'):
        # Linux 交叉编译依赖 WSL 环境，失败时只告警，不阻断 Windows 发布
        invoke_build_step("Rust (Linux) Quern Launcher & Qvm", build_rust_linux, fatal=False)

    # --- C++ AOT 部分 ---
    def build_cpp_windows():
        run_command([
            "clang++", "src\\aot\\main.cpp", "-o", "QuernBuild.exe",
            "-std=c++17", "-static", "-O3", "-s", "-Wall", "-Wextra",
            "-Wno-unused-parameter", "-Wno-unused-variable", "-Wno-unused-function"
        ])
        safe_move(root_path / "QuernBuild.exe", template_path / "Windows" / "QuernBuild.exe")

    def build_cpp_linux():
        run_command([
            "wsl", "g++", f"{_wsl_root}/src/aot/main.cpp",
            "-o", f"{_wsl_root}/QuernBuild",
            "-std=c++17", "-static", "-O3", "-Wall", "-Wextra",
            "-Wno-unused-parameter", "-Wno-unused-variable", "-Wno-unused-function",
            "-Wno-unused-but-set-variable", "-g1", "-fno-omit-frame-pointer"
        ])
        safe_move(root_path / "QuernBuild", template_path / "Linux" / "QuernBuild")

    if targets.get('cpp_windows'):
        invoke_build_step("C++ AOT (Windows)", build_cpp_windows)

    if targets.get('cpp_linux'):
        invoke_build_step("C++ AOT (Linux)", build_cpp_linux)

    # --- Go 翻译机部分 ---
    os.chdir(root_path / "src" / "translator")
    go_bin = tools['go']

    def build_go_windows():
        env = os.environ.copy()
        env.update({"CGO_ENABLED": "0", "GOOS": "windows", "GOARCH": "amd64"})
        run_command([
            go_bin, "build", "-trimpath",
            "-ldflags=-s -w -buildmode=exe",
            "-o", "Quernc.exe", "."
        ], env=env)
        safe_move("Quernc.exe", template_path / "Windows" / "Quernc.exe")

    def build_go_linux():
        env = os.environ.copy()
        env.update({"CGO_ENABLED": "0", "GOOS": "linux", "GOARCH": "amd64"})
        run_command([
            go_bin, "build", "-trimpath",
            "-ldflags=-s -w",
            "-o", "Quernc-linux", "."
        ], env=env)
        safe_move("Quernc-linux", template_path / "Linux" / "Quernc")

    def build_go_macos_arm64():
        env = os.environ.copy()
        env.update({"CGO_ENABLED": "0", "GOOS": "darwin", "GOARCH": "arm64"})
        run_command([
            go_bin, "build", "-trimpath",
            "-ldflags=-s -w",
            "-o", "Quernc-macOS-arm64", "."
        ], env=env)
        safe_move("Quernc-macOS-arm64", template_path / "macOS" / "arm64" / "Quernc")

    if targets.get('go_windows'):
        invoke_build_step("Go (Windows)", build_go_windows)
    if targets.get('go_linux'):
        invoke_build_step("Go (Linux)", build_go_linux)
    if targets.get('go_macos_arm64'):
        invoke_build_step("Go (macOS ARM64)", build_go_macos_arm64)

    # --- QLM 部分 ---
    os.chdir(root_path)
    def build_qlm_windows():
        run_command([
            "clang++", "src\\qlm\\main.cpp", "-o", "Qlm.exe",
            "-std=c++17", "-static", "-O3", "-s", "-Wall", "-Wextra",
            "-Wno-unused-parameter", "-Wno-unused-variable", "-Wno-unused-function"
        ])
        safe_move(root_path / "Qlm.exe", template_path / "Windows" / "Qlm.exe")

    def build_qlm_linux():
        run_command([
            "wsl", "g++", f"{_wsl_root}/src/qlm/main.cpp",
            "-o", f"{_wsl_root}/QuernBuild",
            "-std=c++17", "-static", "-O3", "-Wall", "-Wextra",
            "-Wno-unused-parameter", "-Wno-unused-variable", "-Wno-unused-function",
            "-Wno-unused-but-set-variable", "-g1", "-fno-omit-frame-pointer"
        ])
        safe_move(root_path / "Qlm", template_path / "Linux" / "Qlm")

    if targets.get('qlm_windows'):
        invoke_build_step("QLM (Windows)", build_qlm_windows)
    if targets.get('qlm_linux'):
        invoke_build_step("QLM (Linux)", build_qlm_linux)

    # --- Update 部分 ---
    def build_update_windows():
        run_command([
            "clang++", "src\\update\\main.cpp", "-o", "Updater.exe",
            "-std=c++17", "-static", "-O3", "-s", "-Wall", "-Wextra",
            "-Wno-unused-parameter", "-Wno-unused-variable", "-Wno-unused-function"
        ])
        safe_move(root_path / "Updater.exe", template_path / "Windows" / "Updater.exe")

    def build_update_linux():
        run_command([
            "wsl", "g++", f"{_wsl_root}/src/update/main.cpp",
            "-o", f"{_wsl_root}/Updater",
            "-std=c++17", "-static", "-O3", "-Wall", "-Wextra",
            "-Wno-unused-parameter", "-Wno-unused-variable", "-Wno-unused-function",
            "-Wno-unused-but-set-variable", "-g1", "-fno-omit-frame-pointer"
        ])
        safe_move(root_path / "Updater", template_path / "Linux" / "Updater")

    if targets.get('update_windows'):
        invoke_build_step("Updater (Windows)", build_update_windows)
    if targets.get('update_linux'):
        invoke_build_step("Updater (Linux)", build_update_linux)

    # --- 兼容旧流程的 QVM 重命名逻辑 ---
    # 注意：build_rust_windows() 已经把 cargo 产物直接移动成 Qvm.exe / Quern.exe 了。
    # 只有当代 cargo 还输出 Quern_cargo.exe 时，才需要这里的重命名；
    # 否则会把刚编译出来的 Qvm.exe 删掉、导致打包缺 Qvm.exe。
    os.chdir(root_path)
    old_qvm_path = template_path / "Qvm.exe"
    source_exe_path = template_path / "Quern_cargo.exe"

    if source_exe_path.exists():
        if old_qvm_path.exists():
            print("[INFO] Removing old Qvm.exe...")
            old_qvm_path.unlink()
        print("[MOVE] Renaming Quern_cargo.exe -> Qvm.exe")
        try:
            shutil.move(str(source_exe_path), str(old_qvm_path))
            print("[SUCCESS] Qvm.exe created successfully.")
        except Exception as e:
            print(f"[ERROR] Failed to move/rename Quern_cargo.exe: {e}")
    else:
        if old_qvm_path.exists():
            print("[INFO] Qvm.exe 由构建步骤直接产出，跳过旧的重命名逻辑。")
        else:
            print(f"[WARNING] 没有找到 Qvm.exe，也没有 Quern_cargo.exe（{source_exe_path}）。")

    # --- 打包与安装程序 ---
    def pack_zip():
        zip_path = root_path / "Quern-Linux&Windows-amd64-LSDK.zip"
        run_command([tools['seven_zip'], "a", str(zip_path), f"{template_path}\\*"])
        run_command([tools['seven_zip'], "d", str(zip_path), "setup.iss"])
        dest_zip = versions_path / str(version) / zip_path.name
        safe_move(zip_path, dest_zip)

    def pack_installer():
        run_command([tools['inno_setup'], f"/O{output_path}", f"{template_path}\\setup.iss"])
        installer_path = output_path / "Quern-Windows-amd64-LSDK_Installer.exe"
        dest_installer = versions_path / str(version) / installer_path.name
        safe_move(installer_path, dest_installer)

    if targets.get('pack_zip'):
        invoke_build_step("打包 ZIP", pack_zip)

    if targets.get('pack_installer'):
        invoke_build_step("生成 Inno Setup 安装包", pack_installer)

    # --- 最终部署 ---
    try:
        _deploy = os.environ.get("QUERN_DEPLOY_DIR")
        if _deploy:
            shutil.copytree(template_path / "Windows", _deploy, dirs_exist_ok=True)
            shutil.copy2(template_path / "Windows" / "Updater.exe", _deploy)
    except Exception as e:
        print(f"[WARNING] 最终部署复制失败: {e}")

    print(f"\n[SUCCESS] 所有配置驱动的任务已完成！版本: {version}")
    if (versions_path / str(version)).exists():
        for item in (versions_path / str(version)).iterdir():
            print(f" - {item.name}")

if __name__ == "__main__":
    main()