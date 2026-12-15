# 얼굴 검출(어시스턴트 서버의 덱 연결): 덱 앞면 카메라 영상(JPEG)을 받아 얼굴을 찾고 결과를 돌려준다. 프로토콜은 `toss_assistant.py` 머리 주석에 있다.
#
# 검출기는 InsightFace의 SCRFD다(덱처럼 아래에서 올려다본 역광 얼굴, 기울어진 고개, 안경·헤드폰에서 YuNet보다 훨씬 잘 잡는다).
# InsightFace가 공개한 가중치는 비상업 연구용 라이선스라 저장소에 넣지 않고, 배포 묶음(buffalo_m, buffalo_l)에서 꺼내 쓴다(`nix/toss-assistant.nix`).
#   찾기  얼굴이 없을 때: 긴 변 640으로 줄인 전체 영상을 det_2.5g(입력 320) -> det_10g(입력 480) 순서로 보고, 그래도 없으면
#         영상을 ±25° 돌려 det_2.5g로 한 번씩 더 본다(크게 기울인 고개). 얼굴이 없는 장은 이 모두를 거쳐 약 150ms가 걸린다
#         (덱 쪽 지연 0.3초까지를 허용 범위로 두고 정확도를 우선했다).
#   추적  찾은 뒤: 직전 얼굴 주변(얼굴 크기의 2.2배)을 잘라 det_10g로 입력 224에서 본다. 못 찾으면 그 장은 찾기로 다시 본다.
# 검출 전에 밝기 채널에 CLAHE(국소 대비 평활화)를 적용한다(역광에서 어두운 얼굴의 점수가 크게 오른다).
# onnxruntime은 출력 크기가 모델에 적힌 크기와 다르면 매번 경고(`VerifyOutputSizes`)를 남기는데, SCRFD는 입력에 따라 출력 크기가 바뀌는 모델이라
# 정상 동작에서도 검출마다 여러 줄이 쌓인다. 그래서 onnxruntime 로그는 오류(3) 이상만 남긴다.
# 덱 센서는 가로로 달려 있어 영상이 90도 돌아가 있으므로 세로로 돌려서 찾는다. 어느 쪽으로 돌릴지는 얼굴을 찾을 때까지 두 방향을 모두
# 시도해 정하고, 찾은 뒤에는 그 방향에 머문다(3초 동안 못 찾으면 다시 둘 다 시도한다).
import asyncio
import json
import logging
import struct
import time

import cv2
import numpy as np
import onnxruntime
import websockets
from insightface.model_zoo.scrfd import SCRFD

SEARCH_SIZE = 320
SEARCH_STRONG_SIZE = 480
SEARCH_LONG_SIDE = 640
TILTS = (25, -25)
TRACK_SIZE = 224
TRACK_MARGIN = 2.2
LOSE_AFTER_S = 3.0

log = logging.getLogger("toss-assistant")
onnxruntime.set_default_logger_severity(3)


class Detector:
    """SCRFD 세 개(찾기용 det_2.5g 입력 320, 찾기용 det_10g 입력 480, 추적용 det_10g 입력 224)와 CLAHE.
    onnxruntime은 입력 모양이 바뀔 때마다 실행 계획을 다시 세워 느려지므로, 용도마다 세션을 따로 두고 입력 크기를 바꾸지 않는다."""

    def __init__(self, search_model: str, track_model: str, score: float):
        def load(model, size):
            det = SCRFD(model)
            det.prepare(-1, input_size=(size, size), det_thresh=score)
            return det
        self.search = load(search_model, SEARCH_SIZE)
        self.strong = load(track_model, SEARCH_STRONG_SIZE)
        self.track = load(track_model, TRACK_SIZE)
        self.clahe = cv2.createCLAHE(clipLimit=2.0, tileGridSize=(8, 8))

    def enhance(self, image: np.ndarray) -> np.ndarray:
        ycc = cv2.cvtColor(image, cv2.COLOR_BGR2YCrCb)
        ycc[:, :, 0] = self.clahe.apply(ycc[:, :, 0])
        return cv2.cvtColor(ycc, cv2.COLOR_YCrCb2BGR)

    @staticmethod
    def run(model: SCRFD, image: np.ndarray):
        return model.detect(image, max_num=0)


class Session:
    """덱 한 대와의 연결. 회전 방향, 직전 얼굴, 통계를 기억한다."""

    def __init__(self, detector: Detector, peer: str, rotation: str | None):
        self.detector = detector
        self.peer = peer
        self.fixed = rotation
        self.rotation = rotation
        self.box = None
        self.last_seen = 0.0
        self.frames = 0
        self.tracked = 0
        self.busy = 0.0
        self.window = time.monotonic()

    def find(self, upright: np.ndarray):
        h, w = upright.shape[:2]
        scale = SEARCH_LONG_SIDE / max(w, h)
        small = cv2.resize(upright, (round(w * scale), round(h * scale)), interpolation=cv2.INTER_AREA)
        enhanced = self.detector.enhance(small)
        for model in (self.detector.search, self.detector.strong):
            boxes, kps = self.detector.run(model, enhanced)
            if len(boxes):
                boxes = boxes.copy()
                boxes[:, :4] /= scale
                return boxes, kps / scale
        sh, sw = enhanced.shape[:2]
        for angle in TILTS:
            matrix = cv2.getRotationMatrix2D((sw / 2, sh / 2), angle, 1.0)
            boxes, kps = self.detector.run(self.detector.search, cv2.warpAffine(enhanced, matrix, (sw, sh)))
            if len(boxes):
                back = cv2.invertAffineTransform(matrix)
                pts = kps.reshape(-1, 2) @ back[:, :2].T + back[:, 2]
                kps = pts.reshape(kps.shape)
                corners = []
                for b in boxes:
                    quad = np.array([[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]]) @ back[:, :2].T + back[:, 2]
                    corners.append([*quad.min(axis=0), *quad.max(axis=0), b[4]])
                return np.array(corners) / np.array([scale, scale, scale, scale, 1.0]), kps / scale
        return np.empty((0, 5)), np.empty((0, 5, 2))

    def follow(self, upright: np.ndarray):
        h, w = upright.shape[:2]
        x1, y1, x2, y2 = self.box
        cx, cy, side = (x1 + x2) / 2, (y1 + y2) / 2, max(x2 - x1, y2 - y1) * TRACK_MARGIN
        left, top = int(max(0, cx - side / 2)), int(max(0, cy - side / 2))
        right, bottom = int(min(w, cx + side / 2)), int(min(h, cy + side / 2))
        if right - left < 16 or bottom - top < 16:
            return np.empty((0, 5)), np.empty((0, 5, 2))
        boxes, kps = self.detector.run(self.detector.track, self.detector.enhance(upright[top:bottom, left:right]))
        if len(boxes):
            boxes = boxes.copy()
            boxes[:, [0, 2]] += left
            boxes[:, [1, 3]] += top
            kps = kps + np.array([left, top], np.float32)
        return boxes, kps

    def process(self, jpeg: bytes) -> dict:
        start = time.perf_counter()
        frame = cv2.imdecode(np.frombuffer(jpeg, np.uint8), cv2.IMREAD_COLOR)
        if frame is None:
            raise ValueError("cannot decode JPEG")
        now = time.monotonic()
        if self.box is not None and now - self.last_seen > LOSE_AFTER_S:
            self.rotation = self.fixed
            self.box = None

        boxes, kps, tracking = np.empty((0, 5)), np.empty((0, 5, 2)), False
        rotation = self.rotation or "cw"
        upright = None
        if self.rotation and self.box is not None:
            upright = cv2.rotate(frame, cv2.ROTATE_90_CLOCKWISE if rotation == "cw" else cv2.ROTATE_90_COUNTERCLOCKWISE)
            boxes, kps = self.follow(upright)
            tracking = len(boxes) > 0
        if not len(boxes):
            for candidate in ([self.rotation] if self.rotation else ["cw", "ccw"]):
                if upright is None or candidate != rotation:
                    upright = cv2.rotate(frame, cv2.ROTATE_90_CLOCKWISE if candidate == "cw" else cv2.ROTATE_90_COUNTERCLOCKWISE)
                rotation = candidate
                boxes, kps = self.find(upright)
                if len(boxes):
                    break

        h, w = upright.shape[:2]
        if len(boxes):
            best = int(np.argmax((boxes[:, 2] - boxes[:, 0]) * (boxes[:, 3] - boxes[:, 1])))
            self.rotation = rotation
            self.box = boxes[best, :4].tolist()
            self.last_seen = now
        out = []
        for b, k in zip(boxes, kps):
            out.append({
                "x": float(b[0] / w), "y": float(b[1] / h), "w": float((b[2] - b[0]) / w), "h": float((b[3] - b[1]) / h),
                "score": float(b[4]),
                "landmarks": [[float(p[0] / w), float(p[1] / h)] for p in k],
            })
        ms = (time.perf_counter() - start) * 1000
        self.frames += 1
        self.tracked += tracking
        self.busy += ms
        if now - self.window >= 10:
            log.info("%s: %.1f frames/s, %.1f ms per frame, %d%% tracked, rotation %s", self.peer, self.frames / (now - self.window),
                     self.busy / max(1, self.frames), 100 * self.tracked // max(1, self.frames), self.rotation or "searching")
            self.frames, self.tracked, self.busy, self.window = 0, 0, 0.0, now
        return {"type": "faces", "rotation": rotation, "width": w, "height": h, "ms": round(ms, 1), "tracking": tracking, "faces": out}


async def serve_deck(ws, peer: str, hello: dict, detector: Detector):
    """인증을 마친 덱 연결: 카메라 한 장을 받을 때마다 검출 결과를 돌려준다."""
    rotation = hello.get("rotation")
    log.info("%s: deck connected (rotation %s)", peer, rotation or "auto")
    session = Session(detector, peer, rotation if rotation in ("cw", "ccw") else None)
    try:
        async for message in ws:
            if isinstance(message, str) or len(message) < 5:
                continue
            seq = struct.unpack_from("<I", message)[0]
            try:
                result = await asyncio.to_thread(session.process, message[4:])
            except ValueError as e:
                log.warning("%s: frame %d: %s", peer, seq, e)
                continue
            result["seq"] = seq
            await ws.send(json.dumps(result))
    except websockets.ConnectionClosed:
        pass
    log.info("%s: deck disconnected", peer)
