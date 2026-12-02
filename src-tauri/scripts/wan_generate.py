"""Wan video generation bridge — streams JSON progress to stdout."""
import json
import sys
import os


def emit(data):
    print(json.dumps(data), flush=True)


def main():
    if len(sys.argv) < 3:
        emit({"error": "Usage: wan_generate.py <prompt> <output_path> [--steps N] [--width W] [--height H] [--frames F]"})
        sys.exit(1)

    prompt = sys.argv[1]
    output_path = sys.argv[2]

    steps = 30
    width = 1280
    height = 720
    num_frames = 16
    negative_prompt = ""
    model_id = "Wan-AI/Wan2.1-T2V-1.3B-Diffusers"

    i = 3
    while i < len(sys.argv):
        if sys.argv[i] == "--steps" and i + 1 < len(sys.argv):
            steps = int(sys.argv[i + 1]); i += 2
        elif sys.argv[i] == "--width" and i + 1 < len(sys.argv):
            width = int(sys.argv[i + 1]); i += 2
        elif sys.argv[i] == "--height" and i + 1 < len(sys.argv):
            height = int(sys.argv[i + 1]); i += 2
        elif sys.argv[i] == "--frames" and i + 1 < len(sys.argv):
            num_frames = int(sys.argv[i + 1]); i += 2
        elif sys.argv[i] == "--negative" and i + 1 < len(sys.argv):
            negative_prompt = sys.argv[i + 1]; i += 2
        elif sys.argv[i] == "--model" and i + 1 < len(sys.argv):
            model_id = sys.argv[i + 1]; i += 2
        else:
            i += 1

    os.makedirs(os.path.dirname(output_path) or ".", exist_ok=True)

    emit({"status": "loading", "progress": 0, "message": "Loading Wan model..."})

    try:
        import torch
        from diffusers import WanPipeline
    except ImportError:
        emit({"error": "缺少必要套件，請在影片頁按「一鍵設定環境」安裝"})
        sys.exit(1)

    try:
        device = "cuda" if torch.cuda.is_available() else "cpu"
        dtype = torch.float16 if device == "cuda" else torch.float32

        emit({"status": "loading", "progress": 10, "message": f"Loading {model_id.split('/')[-1]} on {device}..."})
        pipe = WanPipeline.from_pretrained(
            model_id,
            torch_dtype=dtype,
        ).to(device)

        emit({"status": "generating", "progress": 20, "message": f"Generating {num_frames} frames at {width}x{height}..."})

        def step_callback(pipe, step, timestep, callback_kwargs):
            pct = 20 + int(80 * step / steps)
            emit({"status": "generating", "progress": pct, "message": f"Step {step}/{steps}"})
            return callback_kwargs

        result = pipe(
            prompt=prompt,
            negative_prompt=negative_prompt or None,
            num_frames=num_frames,
            width=width,
            height=height,
            num_inference_steps=steps,
            callback_on_step_end=step_callback,
        )

        from diffusers.utils import export_to_video
        export_to_video(result.frames[0], output_path, fps=8)

        emit({
            "status": "done",
            "progress": 100,
            "message": "Video generation complete",
            "output": output_path,
        })
    except Exception as e:
        emit({"error": str(e)})
        sys.exit(1)


if __name__ == "__main__":
    main()
