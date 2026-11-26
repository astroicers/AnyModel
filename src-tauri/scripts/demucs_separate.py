"""Demucs audio separation bridge — streams JSON progress to stdout."""
import json
import sys
import os


def emit(data):
    print(json.dumps(data), flush=True)


def main():
    if len(sys.argv) < 3:
        emit({"error": "Usage: demucs_separate.py <input_file> <output_dir> [stems...]"})
        sys.exit(1)

    input_file = sys.argv[1]
    output_dir = sys.argv[2]
    stems = sys.argv[3:] if len(sys.argv) > 3 else ["vocals", "drums", "bass", "other"]

    if not os.path.isfile(input_file):
        emit({"error": f"File not found: {input_file}"})
        sys.exit(1)

    os.makedirs(output_dir, exist_ok=True)

    emit({"status": "loading", "progress": 0, "message": "Loading Demucs model..."})

    try:
        import demucs.separate
        import torch
    except ImportError:
        emit({"error": "demucs not installed. Run: pip install demucs"})
        sys.exit(1)

    emit({"status": "processing", "progress": 10, "message": "Separating audio sources..."})

    try:
        demucs.separate.main([
            "--two-stems" if len(stems) == 1 else "--name", "htdemucs",
            "-o", output_dir,
            "--filename", "{stem}.{ext}",
            input_file,
        ])
    except SystemExit:
        pass
    except Exception as e:
        emit({"error": str(e)})
        sys.exit(1)

    result_dir = os.path.join(output_dir, "htdemucs")
    outputs = {}
    for stem in stems:
        for ext in ["wav", "mp3", "flac"]:
            path = os.path.join(result_dir, f"{stem}.{ext}")
            if os.path.isfile(path):
                outputs[stem] = path
                break

    emit({
        "status": "done",
        "progress": 100,
        "message": f"Separated {len(outputs)} stems",
        "outputs": outputs,
    })


if __name__ == "__main__":
    main()
