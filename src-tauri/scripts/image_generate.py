"""AnyModel - Stable Diffusion image generation via diffusers."""
import sys
import json
import argparse
import os

def emit(status=None, progress=None, message=None, **extra):
    obj = {}
    if status: obj["status"] = status
    if progress is not None: obj["progress"] = progress
    if message: obj["message"] = message
    obj.update(extra)
    print(json.dumps(obj, ensure_ascii=False), flush=True)

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("prompt")
    parser.add_argument("output_path")
    parser.add_argument("--negative", default="")
    parser.add_argument("--width", type=int, default=512)
    parser.add_argument("--height", type=int, default=512)
    parser.add_argument("--steps", type=int, default=4)
    parser.add_argument("--seed", type=int, default=-1)
    parser.add_argument("--model", default="stabilityai/sdxl-turbo")
    parser.add_argument("--count", type=int, default=1)
    args = parser.parse_args()

    emit(status="loading", progress=0, message="正在載入模型...")

    try:
        import torch
        from diffusers import AutoPipelineForText2Image
    except ImportError as e:
        emit(error=f"缺少套件: {e}. 請先安裝 diffusers, torch, accelerate")
        sys.exit(1)

    device = "cuda" if torch.cuda.is_available() else "cpu"
    dtype = torch.float16 if device == "cuda" else torch.float32

    emit(status="loading", progress=10, message=f"載入 {args.model} ({device})...")

    pipe = AutoPipelineForText2Image.from_pretrained(
        args.model,
        torch_dtype=dtype,
        variant="fp16" if device == "cuda" else None,
    )
    pipe = pipe.to(device)

    if hasattr(pipe, "enable_model_cpu_offload") and device == "cuda":
        try:
            pipe.enable_model_cpu_offload()
        except Exception:
            pass

    emit(status="generating", progress=30, message="開始生成...")

    generator = None
    if args.seed >= 0:
        generator = torch.Generator(device=device).manual_seed(args.seed)

    output_dir = os.path.dirname(args.output_path) or "."
    os.makedirs(output_dir, exist_ok=True)
    base, ext = os.path.splitext(args.output_path)
    if not ext:
        ext = ".png"

    generated_files = []
    for i in range(args.count):
        pct = 30 + int(60 * (i / max(args.count, 1)))
        emit(status="generating", progress=pct, message=f"生成第 {i+1}/{args.count} 張...")

        result = pipe(
            prompt=args.prompt,
            negative_prompt=args.negative or None,
            width=args.width,
            height=args.height,
            num_inference_steps=args.steps,
            generator=generator,
            guidance_scale=0.0 if "turbo" in args.model.lower() else 7.5,
        )

        if args.count == 1:
            path = f"{base}{ext}"
        else:
            path = f"{base}_{i+1}{ext}"

        result.images[0].save(path)
        generated_files.append(path)

    emit(
        status="done",
        progress=100,
        message=f"完成！已生成 {len(generated_files)} 張圖片",
        output_files=generated_files,
    )

if __name__ == "__main__":
    main()
