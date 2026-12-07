"""Score local sherpa-onnx Whisper transcription against labelled mono PCM WAV files."""

import argparse
from collections import Counter
import json
import math
from pathlib import Path
import statistics
import time
import unicodedata
import wave

import numpy as np
import sherpa_onnx

SAMPLE_RATE = 16_000
LANGUAGES = ("English", "Tamil", "Tanglish")


def words(text):
    normalized = unicodedata.normalize("NFKC", text).casefold()
    separated = (
        char if unicodedata.category(char)[0] in ("L", "M", "N") else " "
        for char in normalized
    )
    return "".join(separated).split()


def edit_count(reference, hypothesis):
    prior = list(range(len(hypothesis) + 1))
    for position, reference_word in enumerate(reference, start=1):
        current = [position]
        for column, hypothesis_word in enumerate(hypothesis, start=1):
            current.append(min(
                current[-1] + 1, prior[column] + 1,
                prior[column - 1] + (reference_word != hypothesis_word),
            ))
        prior = current
    return prior[-1]


def load_audio(path):
    with wave.open(str(path), "rb") as audio:
        if (audio.getnchannels(), audio.getsampwidth(), audio.getframerate()) != (1, 2, SAMPLE_RATE):
            raise ValueError("Each recording must be 16 kHz, mono, and 16-bit PCM.")
        if not 0 < audio.getnframes() <= 30 * SAMPLE_RATE:
            raise ValueError("Each recording must be between 0 and 30 seconds.")
        frames = audio.readframes(audio.getnframes())
    return np.frombuffer(frames, dtype="<i2").astype(np.float32) / 32768.0


def percentiles(values):
    ordered = sorted(values)
    return {
        "p50": round(statistics.median(ordered), 2),
        "p95": round(ordered[math.ceil(0.95 * len(ordered)) - 1], 2),
        "max": round(ordered[-1], 2),
    }


def summarize(cases):
    word_count = sum(case["reference_words"] for case in cases)
    edits = sum(case["word_edits"] for case in cases)
    return {
        "clips": len(cases),
        "reference_words": word_count,
        "word_edits": edits,
        "word_error_rate_percent": round(100 * edits / word_count, 2),
        "decode_ms": percentiles([case["decode_ms"] for case in cases]),
        "real_time_factor": percentiles([case["decode_ms"] / case["audio_ms"] for case in cases]),
        "detected_language": dict(Counter(case["detected_language"] for case in cases)),
    }


def measure(model, clips, args):
    started = time.perf_counter_ns()
    if args.engine == "omnilingual":
        recognizer = sherpa_onnx.OfflineRecognizer.from_omnilingual_asr_ctc(
            model=str(model / "model.int8.onnx"), tokens=str(model / "tokens.txt"),
            num_threads=args.threads, provider="cpu",
        )
    else:
        recognizer = sherpa_onnx.OfflineRecognizer.from_whisper(
            encoder=str(model / f"{args.whisper_model}-encoder.int8.onnx"),
            decoder=str(model / f"{args.whisper_model}-decoder.int8.onnx"),
            tokens=str(model / f"{args.whisper_model}-tokens.txt"),
            language=args.force_language or "",
            task="transcribe",
            num_threads=args.threads,
            provider="cpu",
        )
    initialization = (time.perf_counter_ns() - started) / 1e6
    results = []
    for item, samples in clips:
        started = time.perf_counter_ns()
        stream = recognizer.create_stream()
        if args.language_candidates:
            stream.set_option("language_candidates", args.language_candidates)
        if args.max_tokens_per_second:
            stream.set_option("max_tokens_per_second", str(args.max_tokens_per_second))
        stream.accept_waveform(SAMPLE_RATE, samples)
        recognizer.decode_stream(stream)
        result = stream.result
        elapsed = (time.perf_counter_ns() - started) / 1e6
        reference = words(item["text"])
        case = {
            "clip": item["file"],
            "language": item["language"],
            "reference_words": len(reference),
            "word_edits": edit_count(reference, words(result.text)),
            "detected_language": result.lang.removeprefix("<|").removesuffix("|>") or "unreported",
            "audio_ms": len(samples) * 1000 / SAMPLE_RATE,
            "decode_ms": round(elapsed, 2),
        }
        if args.include_transcripts:
            case.update(reference=item["text"], transcript=result.text)
        results.append(case)
    groups = {language: [case for case in results if case["language"] == language]
              for language in LANGUAGES}
    return {
        "runtime": sherpa_onnx.__version__,
        "engine": args.engine,
        "threads": args.threads,
        "language_mode": args.force_language or args.language_candidates or "automatic",
        "max_tokens_per_second": args.max_tokens_per_second or "runtime default",
        "model_init_ms": round(initialization, 2),
        "by_language": {language: summarize(cases) if cases else None for language, cases in groups.items()},
        "missing_languages": [language for language, cases in groups.items() if not cases],
        "clips": results,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", required=True, type=Path)
    parser.add_argument("--engine", choices=("whisper", "omnilingual"), default="whisper")
    parser.add_argument("--whisper-model", choices=("tiny", "base", "small"), default="tiny")
    parser.add_argument("--manifest", required=True, type=Path)
    language_group = parser.add_mutually_exclusive_group()
    language_group.add_argument("--language-candidates", help="Optional Whisper language IDs, e.g. en,ta")
    language_group.add_argument("--force-language", help="Optional fixed Whisper language ID, e.g. ta")
    parser.add_argument("--only", choices=LANGUAGES, help="Evaluate one corpus group")
    parser.add_argument("--max-tokens-per-second", type=int, help="Optional Whisper decoding length cap")
    parser.add_argument("--threads", type=int, default=2)
    parser.add_argument("--include-transcripts", action="store_true")
    args = parser.parse_args()
    if args.threads < 1:
        parser.error("threads must be positive")
    if args.max_tokens_per_second is not None and args.max_tokens_per_second < 1:
        parser.error("max-tokens-per-second must be positive")
    if args.engine == "omnilingual" and (args.language_candidates or args.force_language or
                                          args.max_tokens_per_second):
        parser.error("language candidates and the token cap are Whisper-only settings")
    entries = json.loads(args.manifest.read_text(encoding="utf-8-sig"))
    if not entries or any(item["language"] not in LANGUAGES or not words(item["text"]) for item in entries):
        parser.error("manifest must label at least one clip with English, Tamil, or Tanglish reference text")
    if args.only:
        entries = [item for item in entries if item["language"] == args.only]
        if not entries:
            parser.error(f"manifest has no {args.only} clips")
    clips = [(item, load_audio(args.manifest.parent / item["file"])) for item in entries]
    results = measure(args.model, clips, args)
    print(json.dumps(results, ensure_ascii=True, indent=2))


if __name__ == "__main__":
    main()
