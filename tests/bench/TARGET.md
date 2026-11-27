# 對話防重複回測：目標（2026-11-27 量測前寫下，凍結）

- 模型：MiniCPM5-1B-Q4_K_M.gguf；引擎：llama-server b12777，由回測者自行啟動在 7871 埠，送請求前確認該埠擁有者就是剛啟動的 PID。
- 條件 A（現況）：`temperature 0.7, max_tokens 2048`。
- 條件 B（DRY）：條件 A ＋ `dry_multiplier 0.8, dry_base 1.75, dry_allowed_length 2`。
- 提示詞：`loop_bench.py` 內固定 20 則（17 則一般中文、3 則 Python 程式碼），每則 seed 1、2、3，每個條件共 60 次生成。
- 迴圈判定（獨立於 App 偵測器的規則）：回覆內容或思考內容中，有一段 20 字以上的文字連續出現 3 次以上（unit + unit + unit 緊接）。
- 目標：B 的迴圈率 ≤ A 的迴圈率 × 0.5。A 為 0 時改為「B 也為 0」。
- 副作用：3 則程式碼題，B 的回覆中第一個 Python 程式碼區塊能被 `ast.parse` 解析的次數不少於 A。
- 沒達成就照實回報數字，不調整參數重跑。
