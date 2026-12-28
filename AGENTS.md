# XMedia Agent Guidelines

## 分支模型（必须遵守）

本仓库采用 `main` + `dev` 双分支模型：

- `main`：稳定发布分支。只接受来自 `dev` 的合入，始终保持可构建、可发布。
- `dev`：日常开发分支。所有功能开发、重构、修复、文档更新与提交都在这里进行。
- 当开发达到阶段性里程碑（一组功能完成、验证通过、准备对外发布）时，才把 `dev` 合并回 `main`，并在 `main` 上发布一个新版本。

## 开发规范：只在 dev 上进行

- **禁止在 `main` 分支直接进行日常开发和提交。**
  - 仓库根目录（`/data/code/github/waittide/xmedia`）固定检出 `main`，仅用于稳定发布、合入 `dev` 及打 `v*` 发布 tag。
- **所有日常开发、重构、修复与提交必须在 `.worktree/dev`（`dev` 分支）中完成。**
  - 即使当前会话默认工作目录（cwd）在仓库根目录（`main`），在修改代码、运行构建测试或执行 `git commit` 前，**必须先检查分支并切换到 `.worktree/dev` 下操作**（所有文件读写与命令路径均以 `.worktree/dev` 为准）。
  - 动工前建议先确认：`git -C .worktree/dev branch --show-current` 应为 `dev`。
  - 如 `.worktree/dev` 不存在，先用 `git worktree add .worktree/dev dev` 创建。
- 若 `dev` 落后于 `main`，先在 `.worktree/dev` 中同步最新 `main`（`git merge --ff-only main` 或 `git rebase main`）。

## 发版流程（dev → main → 新版本）

仅在用户明确要求合入主干或发版时执行；未得到确认前不要改动 `main`、不要打 tag。

1. **确认可发布**：`.worktree/dev` 工作区干净，且下方「提交与验证规范」中的检查全部通过。
2. **更新版本号**：在 `dev` 上统一升级版本号，同步以下位置后以 `chore(release): bump version to x.y.z` 提交：
   - `Cargo.toml` 的 `workspace.package.version` 与 `apps/xmedia-app/Cargo.toml`
   - `Cargo.lock`、`apps/xmedia-app/Cargo.lock`
   - `web/package.json` 及 `web/src/components/settings/SettingsGeneralTab.vue` 中的版本回退值
   - `apps/xmedia-app/ios/project.yml`（`MARKETING_VERSION` / `CURRENT_PROJECT_VERSION`）
   - `apps/xmedia-app/macos/Info.plist`（`CFBundleShortVersionString` / `CFBundleVersion`）
3. **合并到 main**：在仓库根目录（`main` 工作区）将 `dev` 合并进来，优先保持线性历史（`git merge --ff-only dev`）；无法快进时再按需解决冲突后提交。
4. **打发布 tag**：在 `main` 上创建 `vX.Y.Z` 注解 tag（如 `git tag -a v0.3.0 -m "v0.3.0"`）。
5. **推送发布**：推送 `main` 与 tag（`git push origin main`、`git push origin vX.Y.Z`），触发 `.github/workflows/build.yml` 的 `v*` 构建与发布。
6. 发布完成后回到 `.worktree/dev` 继续开发；必要时把最新的 `main` 同步回 `dev`。

## 提交与验证规范

- 提交遵循 Conventional Commits，按功能点拆分为清晰的原子提交。
- Rust workspace 使用 Edition 2024（注意 `gen` 为保留关键字），提交前在 `.worktree/dev` 中完成以下检查并消除 warning：
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo check -p xmedia --bin xmedia --all-features`
  - `cargo test --workspace`
- Web 前端改动提交前在 `.worktree/dev/web` 中验证构建：
  - `npm run build`
