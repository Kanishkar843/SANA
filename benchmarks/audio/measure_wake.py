"""Measure offline keyword spotting on local mono, 16 kHz PCM WAV files."""

import argparse
import json
import math
import statistics
import tempfile
import time
import wave
from pathlib import Path

import numpy as np
import sentencepiece
import sherpa_onnx

SAMPLE_RATE = 16_000
CHUNK_SIZE = 1_600
MODEL_SUFFIX = "epoch-12-avg-2-chunk-16-left-64"


def load_clip(path):
    with wave.open(str(path), "rb") as audio:
        if (audio.getnchannels(), audio.getsampwidth(), audio.getframerate()) != (1, 2, SAMPLE_RATE):
            raise ValueError("Each fixture must be mono, 16-bit PCM, and 16 kHz.")
        frames = audio.readframes(audio.getnframes())
    return np.frombuffer(frames, dtype="<i2").astype(np.float32) / 32768.0


def spot(spotter, samples):
    stream = spotter.create_stream()
    padded = np.pad(samples, (0, SAMPLE_RATE // 2))
    for position in range(0, len(padded), CHUNK_SIZE):
        chunk = padded[position:position + CHUNK_SIZE]
        stream.accept_waveform(SAMPLE_RATE, chunk)
        while spotter.is_ready(stream):
            spotter.decode_stream(stream)
            if spotter.get_result(stream) == "Sana":
                return 1000 * (position + len(chunk)) / SAMPLE_RATE
    return None


def evaluate(model, keywords_file, clips, threshold):
    start_ms = time.perf_counter_ns()
    spotter = sherpa_onnx.KeywordSpotter(
        **{part: str(model / f"{part}-{MODEL_SUFFIX}.int8.onnx")
           for part in ("encoder", "decoder", "joiner")},
        tokens=str(model / "tokens.txt"),
        keywords_file=str(keywords_file),
        num_threads=1,
        provider="cpu",
        keywords_threshold=threshold,
    )
    init_ms = (time.perf_counter_ns() - start_ms) / 1e6
    detection = []
    durations = []
    false_positives = false_negatives = 0
    for expected, samples in clips:
        start_ms = time.perf_counter_ns()
        observed = spot(spotter, samples)
        durations.append((time.perf_counter_ns() - start_ms) / 1e6)
        false_positives += observed is not None and not expected
        false_negatives += observed is None and expected
        if observed is not None and expected:
            detection.append(observed)
    ordered = sorted(durations)
    return {
        "threshold": threshold,
        "positives": sum(expected for expected, _ in clips),
        "negatives": sum(not expected for expected, _ in clips),
        "false_positives": false_positives,
        "false_negatives": false_negatives,
        "model_init_ms": round(init_ms, 2),
        "compute_ms_per_clip_p50": round(statistics.median(ordered), 2),
        "compute_ms_per_clip_p95": round(ordered[math.ceil(len(ordered) * 0.95) - 1], 2),
        "compute_ms_per_clip_max": round(ordered[-1], 2),
        "first_detection_ms_from_clip_start_p50": statistics.median(detection) if detection else None,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", required=True, type=Path)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--threshold", nargs="+", type=float, default=[0.15, 0.25, 0.4])
    args = parser.parse_args()
    if any(not 0 < value <= 1 for value in args.threshold):
        parser.error("thresholds must be in the range (0, 1]")
    entries = json.loads(args.manifest.read_text(encoding="utf-8-sig"))
    if not entries or any(type(item["wake"]) is not bool for item in entries):
        parser.error("expected a nonempty manifest with boolean wake values")
    clips = [(item["wake"], load_clip(args.manifest.parent / item["file"])) for item in entries]
    tokenizer = sentencepiece.SentencePieceProcessor(model_file=str(args.model / "bpe.model"))
    tokens = tokenizer.encode_as_pieces("SANA")
    with tempfile.TemporaryDirectory(prefix="sana-keywords-") as folder:
        keywords = Path(folder) / "keywords.txt"
        keywords.write_text(f"{' '.join(tokens)} @Sana\n", encoding="utf-8")
        results = [evaluate(args.model, keywords, clips, value) for value in args.threshold]
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
