<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/logo.svg">
    <img alt="AnyModel" src="docs/logo.svg" width="360">
  </picture>
</p>

<p align="center">
  本地 AI 啟動器——離線運行、零資料收集、免安裝即用。
</p>

AnyModel 讓你在自己的電腦上運行大型語言模型、圖片生成、影片生成、音源分離和語音辨識，不需要雲端帳號，不傳送任何資料。

## 功能

### 對話
- 串流生成，即時顯示 token/s
- 程式碼高亮 + 一鍵複製
- DRY（Don't Repeat Yourself）取樣防止重複輸出
- Thinking mode 支援

### 模型管理
- 本地匯入 GGUF 模型
- HuggingFace 搜尋與一鍵下載
- 自動 GGUF 轉檔（safetensors/PyTorch → GGUF）
- VRAM 自動分層——根據顯卡記憶體自動計算 GPU offload 層數

### 圖片生成
- SDXL Turbo（快速）/ SDXL Base 1.0 / SD 1.5（輕量）
- 多種畫幅預設（512² ~ 1024²）
- 本地 Python pipeline，不需雲端

### 影片生成
- Wan 2.1 文字生影片（1.3B 輕量版 / 14B 完整版可選）
- 480p / 720p / 1080p 解析度
- 自訂時長、步數

### 音訊處理
- Demucs 音源分離（人聲/伴奏/鼓/貝斯）
- Whisper 語音辨識

### Agent
- LLM 自動規劃與執行
- Python / PowerShell 腳本執行
- 檔案讀寫操作
- 工作目錄隔離

> ⚠️ **安全提醒**：Agent 功能允許 LLM 執行任意腳本，目前無沙箱隔離。請僅在信任的環境中使用，並注意 LLM 生成的指令可能造成非預期的系統操作。

### 硬體與引擎
- GPU 偵測（NVIDIA CUDA compute capability + Tensor Core 資訊）
- 系統硬體掃描（VRAM / RAM / CPU / 磁碟）
- 模型推薦——根據硬體推薦適合的模型尺寸與量化
- llama.cpp 推理引擎自動安裝
- 引擎參數設定（port / GPU layers / context length / threads）

### 其他
- LAN 模式——同網路的其他裝置透過 Bearer Token 連入使用
- 前置檢查（WebView2 / VC++ / CUDA Runtime）
- 可攜資料根——所有資料存在 App 目錄內
- Windows Job Object 綁定引擎生命週期，App 關閉引擎自動停止
- PWA 支援
- 深色 / 淺色 / 跟隨系統主題

## 系統需求

- **作業系統**：Windows 10 (1803+) / Windows 11
- **WebView2**：必要（Windows 11 內建；Windows 10 需手動安裝，App 會引導）
- **GPU**（選用）：NVIDIA GPU + CUDA 驅動可加速推理；無 GPU 仍可用 CPU 運行
  - 圖片生成（SDXL Turbo）：≥4 GB VRAM
  - 影片生成（Wan 1.3B）：≥12 GB VRAM；Wan 14B 需 ≥24 GB
- **記憶體**：建議 8 GB 以上（運行 7B 模型）；16 GB 以上可運行更大模型
- **磁碟**：依下載的模型大小而定，建議預留 10 GB 以上

## 快速開始

### 從 Release 下載（免安裝）

1. 前往 [Releases](https://github.com/astroicers/AnyModel/releases) 下載 `AnyModel_x.x.x_x64-portable.zip`
2. 解壓到任意位置
3. 執行 `AnyModel/anymodel.exe`

不需要安裝程式、不寫註冊表、不汙染系統目錄。所有資料都存在 App 旁邊。

### 從原始碼建置

需要：[Node.js](https://nodejs.org/) 18+、[Rust](https://rustup.rs/) 1.77+、[Tauri CLI](https://tauri.app/)

```bash
# 安裝前端依賴
npm install

# 開發模式
npm run tauri dev

# 建置發行版
npm run tauri build
```

建置產物在 `src-tauri/target/release/bundle/` 內。

## 技術棧

| 層 | 技術 |
|---|------|
| 框架 | [Tauri 2](https://tauri.app/) |
| 後端 | Rust |
| 前端 | [Svelte 5](https://svelte.dev/) + TypeScript |
| 推理引擎 | [llama.cpp](https://github.com/ggerganov/llama.cpp) |
| AI Pipeline | Python (diffusers, demucs, whisper, torch) |
| 建置 | Vite 6 |

## 專案結構

```
anymodel/
├── src/                    # 前端（Svelte 5）
│   └── lib/
│       ├── components/     # 頁面元件（Chat, Models, Image, Video, Audio, Agent, Settings）
│       ├── stores/         # 狀態管理
│       ├── chat/           # 對話邏輯（串流、DRY 取樣）
│       └── api.ts          # Tauri IPC 呼叫
├── src-tauri/              # 後端（Rust）
│   └── src/
│       ├── lib.rs          # Tauri command handlers
│       ├── sidecar.rs      # 引擎生命週期管理
│       ├── hardware.rs     # 硬體偵測與模型推薦
│       ├── gpu.rs          # GPU / CUDA 偵測
│       ├── huggingface.rs  # HuggingFace API
│       ├── gguf_build.rs   # GGUF 轉檔
│       ├── python_env.rs   # Python 環境管理
│       ├── engine_installer.rs  # 引擎自動安裝
│       ├── config.rs       # 可攜設定
│       ├── pipeline.rs     # Python pipeline 執行
│       ├── prereq.rs       # 前置檢查
│       ├── job.rs          # Windows Job Object
│       └── models.rs       # 模型掃描
│   └── scripts/            # Python pipeline 腳本
└── public/                 # 靜態資源
```

## 安全設計

- **零資料收集**——不傳送任何使用者資料、模型資料或遙測
- **路徑穿越防護**——HuggingFace 下載檔名經過 `Path::file_name()` 消毒
- **路徑白名單驗證**——模型目錄限制在 C–F 磁碟，排除系統目錄
- **刪除前驗證**——模型刪除前用 `canonicalize` 確認檔案在模型目錄內
- **引擎生命週期綁定**——Windows Job Object 確保 App 關閉時引擎一同停止
- **LAN 存取需 Token**——區域網路模式啟用時，所有請求須帶 Bearer Token
- **CSP 限制**——只允許連接 localhost

## 授權

[MIT License](LICENSE)
