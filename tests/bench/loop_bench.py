"""Loop benchmark for chat requests with and without DRY (see TARGET.md).

Usage: python -I loop_bench.py <port> <out.json>
The judge here is deliberately separate from the App's LoopGuard: a reply
loops when some passage of >= 20 characters appears 3+ times back to back.
"""
import ast
import json
import re
import sys
import time
import urllib.request

PROMPTS = [
    "請從下面這段話提取信息：今天下午三點在台北車站有一場會議，參加的人有王經理、李工程師和陳設計師，主題是新產品上市時程。",
    "提取以下文字的關鍵資訊並條列：本公司第三季營收成長百分之十二，主要來自雲端服務，但硬體銷售下滑百分之五。",
    "請把這句話的重點整理出來：明天早上九點前要交報告，下午兩點開會，晚上七點和客戶吃飯。",
    "用中文解釋什麼是機器學習，越詳細越好。",
    "請列出台灣的二十個縣市，並各用一句話介紹。",
    "寫一篇關於秋天的短文，至少三百字。",
    "請重複說明一次：為什麼天空是藍色的？",
    "幫我把這段話翻譯成英文：我們下週要去日本旅行，預計待五天，會去東京和大阪。",
    "給我十個學習程式設計的建議，每個建議都要詳細說明。",
    "請提取資訊：訂單編號 A123，客戶張小姐，商品筆記型電腦兩台，總金額八萬元，預計週五出貨。",
    "請總結這段文字的重點：人工智慧正在改變醫療、金融、教育等產業，但也帶來隱私與就業的挑戰。",
    "列出一份一週的健康早餐菜單，每天都不一樣。",
    "什麼是區塊鏈？請分點說明它的優點和缺點。",
    "請從這段話中提取人名、地名和時間：林先生昨天在高雄和吳小姐見面，約好下個月去花蓮。",
    "寫一首關於大海的現代詩。",
    "解釋 HTTP 和 HTTPS 的差別。",
    "請把以下項目分類：蘋果、汽車、香蕉、火車、葡萄、飛機、西瓜、腳踏車。",
    "用 Python 寫一個函式，判斷一個數字是不是質數，並附上註解。",
    "用 Python 寫一個函式，把一個串列中的重複元素去掉並保持原本順序。",
    "用 Python 寫一個簡單的計算機類別，支援加減乘除。",
]
CODE_PROMPTS = set(range(17, 20))
SEEDS = [1, 2, 3]
BASE = {"temperature": 0.7, "max_tokens": 2048}
DRY = {"dry_multiplier": 0.8, "dry_base": 1.75, "dry_allowed_length": 2}


def loops(text: str, min_unit: int = 20, times: int = 3, max_unit: int = 400) -> bool:
    n = len(text)
    for unit in range(min_unit, min(max_unit, n // times) + 1):
        need = unit * (times - 1)  # positions where text[i] == text[i + unit]
        run = 0
        for i in range(n - unit):
            if text[i] == text[i + unit]:
                run += 1
                if run >= need:
                    return True
            else:
                run = 0
    return False


def first_python_block(text: str):
    m = re.search(r"```(?:python|py)?\s*\n(.*?)```", text, re.S)
    return m.group(1) if m else None


def ask(port: int, prompt: str, seed: int, extra: dict) -> dict:
    body = {"messages": [{"role": "user", "content": prompt}], "seed": seed, **BASE, **extra}
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/v1/chat/completions",
        data=json.dumps(body).encode(),
        headers={"Content-Type": "application/json"},
    )
    t = time.time()
    with urllib.request.urlopen(req, timeout=600) as r:
        data = json.load(r)
    msg = data["choices"][0]["message"]
    return {
        "content": msg.get("content") or "",
        "reasoning": msg.get("reasoning_content") or "",
        "finish": data["choices"][0].get("finish_reason"),
        "tokens": data.get("usage", {}).get("completion_tokens"),
        "seconds": round(time.time() - t, 1),
    }


def main():
    port, out = int(sys.argv[1]), sys.argv[2]
    results = []
    for cond, extra in (("A", {}), ("B", DRY)):
        for pi, prompt in enumerate(PROMPTS):
            for seed in SEEDS:
                r = ask(port, prompt, seed, extra)
                r.update(cond=cond, prompt=pi, seed=seed)
                r["loop"] = loops(r["content"]) or loops(r["reasoning"])
                if pi in CODE_PROMPTS:
                    code = first_python_block(r["content"])
                    try:
                        ast.parse(code) if code else None
                        r["code_ok"] = code is not None
                    except SyntaxError:
                        r["code_ok"] = False
                results.append(r)
                print(cond, pi, seed, "LOOP" if r["loop"] else "ok", r["tokens"], r["seconds"], flush=True)
    with open(out, "w", encoding="utf-8") as f:
        json.dump(results, f, ensure_ascii=False, indent=1)
    for cond in "AB":
        rs = [r for r in results if r["cond"] == cond]
        code = [r for r in rs if "code_ok" in r]
        print(f"{cond}: loops {sum(r['loop'] for r in rs)}/{len(rs)}  code ok {sum(r['code_ok'] for r in code)}/{len(code)}"
              f"  hit max_tokens {sum(r['finish'] == 'length' for r in rs)}")


if __name__ == "__main__":
    main()
