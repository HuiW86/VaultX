# VaultX

面向 macOS 的本地密码管理器，通过桌面应用管理凭据并提供快捷访问入口。

VaultX stores credentials locally and provides a quick-access window on macOS. 查看[界面截图](docs/screenshots/)了解锁屏、列表与录入流程，设计约束见[产品规格](docs/product-spec.md)。

## Screenshots / 截图

| Lock Screen / 锁屏 | Main View / 主界面 | Entry Form / 新建条目 |
|:---:|:---:|:---:|
| ![Lock Screen](docs/screenshots/lock-screen.png) | ![Main View](docs/screenshots/main-view.png) | ![Entry Form](docs/screenshots/entry-form.png) |

## Why VaultX? / 为什么选择 VaultX？

Mainstream password managers (1Password, LastPass) force cloud subscriptions. VaultX keeps everything local with a polished, modern UI inspired by 1Password 8.

主流密码管理器（1Password、LastPass）强制使用云订阅。VaultX 将所有数据保留在本地，同时提供媲美 1Password 8 的精致现代界面。

## Features / 功能特性

- **Local-only storage / 纯本地存储** — SQLCipher encrypted database, no cloud dependency / SQLCipher 加密数据库，无云端依赖
- **Strong encryption / 强加密** — Argon2id key derivation + AES-256-GCM field-level encryption / Argon2id 密钥派生 + AES-256-GCM 字段级加密
- **1Password-style UI / 1Password 风格界面** — Three-panel layout with dark theme / 三栏布局，暗色主题
- **Touch ID unlock / 触控 ID 解锁** — macOS biometric authentication via Keychain / 通过钥匙串实现 macOS 生物识别认证
- **Password generator / 密码生成器** — Random and diceware (passphrase) modes with strength meter / 随机和 Diceware（助记短语）模式，带强度指示
- **Auto-lock / 自动锁定** — Configurable timeout with sleep detection / 可配置超时时间，支持睡眠检测
- **Clipboard security / 剪贴板安全** — Auto-clear after configurable delay, Rust-owned (no JS timers) / 可配置延迟后自动清除，Rust 原生控制
- **Search / 搜索** — Instant fuzzy search across all entries / 全条目即时模糊搜索
- **Recovery kit / 恢复工具包** — 128-bit recovery key for master password reset / 128 位恢复密钥，用于重置主密码
- **Brute-force protection / 暴力破解防护** — Exponential backoff on failed attempts / 失败尝试指数退避
- **i18n / 国际化** — English and Chinese (Simplified) supported / 支持英文和简体中文

## Tech Stack

| Layer | Technology |
|-------|-----------|
| Desktop framework | [Tauri 2](https://v2.tauri.app/) |
| Frontend | React 19 + TypeScript + Tailwind CSS 4 |
| Backend | Rust (edition 2021, MSRV 1.77.2) |
| Database | SQLCipher (SQLite with full-database encryption) |
| Crypto | Argon2id (KDF) + AES-256-GCM (field encryption) |
| State management | Zustand (frontend) + Mutex\<AppState\> (Rust) |

📋 **Full version-pinned snapshot**: [`docs/tech-stack.md`](docs/tech-stack.md) — exhaustive dependency matrix, CI build targets, upgrade workflow.

## Prerequisites

- macOS (Apple Silicon or Intel)
- [Rust](https://rustup.rs/) (latest stable)
- [Node.js](https://nodejs.org/) >= 18
- [pnpm](https://pnpm.io/)

## Getting Started

```bash
# Clone the repo
git clone https://github.com/HuiW86/VaultX.git
cd VaultX

# Install dependencies
pnpm install

# Run in development mode
npx tauri dev

# Build for production
npx tauri build
```

## Architecture

```
src-tauri/src/
  crypto/        — Argon2id + AES-256-GCM
  db/            — SQLCipher connection, schema, queries, search
  commands/      — Tauri IPC command handlers
  vault/         — Key lifecycle: create/unlock/recovery/migration/Keychain
  clipboard.rs   — Clipboard ownership: timed clear, clear on lock
  state.rs       — AppState (db, dek, legacy, last_activity)

src/
  components/    — React UI (layout, lock, entry, search, settings)
  stores/        — Zustand stores (app, vault, search, settings)
  i18n/          — Internationalization (en, zh-CN)
  lib/           — API types + invoke wrappers
  styles/        — Design tokens (CSS custom properties)
```

## Security Model

1. **Database encryption**: SQLCipher encrypts the entire DB file at rest
2. **Field encryption**: Sensitive fields (`password`, `hidden`, `card_number`) are additionally encrypted with AES-256-GCM
3. **Key derivation**: Master password → Argon2id → KEK, which wraps a random 256-bit vault data key (DEK); the recovery key wraps the same DEK (see [`docs/contracts/vault-key-lifecycle.md`](docs/contracts/vault-key-lifecycle.md))
4. **Memory safety**: DEK wrapped in `Zeroizing<[u8; 32]>`, zeroized on lock/exit
5. **Lock clears everything**: Rust state (zeroize + close DB) + React stores (reset) + clipboard (a secret VaultX copied is cleared on manual and auto lock)
6. **Clipboard**: copied secrets are cleared after the `clipboard_clear_seconds` setting, only if the clipboard still holds them and no newer copy was made

## Author / 作者

**Eric Wang** — [GitHub](https://github.com/HuiW86) | WeChat: 759705

Creator of [SkillNav](https://skillnav.dev) — helping Chinese developers discover, evaluate, and use AI Agent tools. We track the AI agent ecosystem and provide structured tool navigation, daily curated news, and in-depth technical columns.

[SkillNav](https://skillnav.dev) 帮助中文开发者发现、评估和使用 AI Agent 工具。我们持续追踪 AI 智能体生态，提供结构化的工具导航、每日精选资讯和深度技术专栏。

## License

[MIT](LICENSE)
