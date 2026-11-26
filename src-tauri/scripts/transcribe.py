"""Speech-to-text bridge using Whisper — streams JSON progress to stdout."""
import json
import sys
import os


def emit(data):
    print(json.dumps(data), flush=True)


def main():
    if len(sys.argv) < 2:
        emit({"error": "Usage: transcribe.py <audio_file> [model_size]"})
        sys.exit(1)

    audio_file = sys.argv[1]
    model_size = sys.argv[2] if len(sys.argv) > 2 else "base"

    if not os.path.isfile(audio_file):
        emit({"error": f"File not found: {audio_file}"})
        sys.exit(1)

    emit({"status": "loading", "progress": 0, "message": f"Loading Whisper {model_size} model..."})

    try:
        import whisper
    except ImportError:
        emit({"error": "openai-whisper not installed. Run: pip install openai-whisper"})
        sys.exit(1)

    try:
        model = whisper.load_model(model_size)
        emit({"status": "processing", "progress": 20, "message": "Transcribing audio..."})

        result = model.transcribe(audio_file, verbose=False)
        text = result.get("text", "").strip()
        language = result.get("language", "unknown")
        segments = []
        for seg in result.get("segments", []):
            segments.append({
                "start": round(seg["start"], 2),
                "end": round(seg["end"], 2),
                "text": seg["text"].strip(),
            })

        emit({
            "status": "done",
            "progress": 100,
            "message": "Transcription complete",
            "text": text,
            "language": language,
            "segments": segments,
        })
    except Exception as e:
        emit({"error": str(e)})
        sys.exit(1)


if __name__ == "__main__":
    main()
