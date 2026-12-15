//! ONNX 모델 고치기: GPU(WebGPU)가 지원하지 않는 연산을 같은 뜻의 지원 연산으로 바꾼다.
//!
//! 이 커넥터가 쓰는 ONNX Runtime(1.31)의 WebGPU 실행 공급자에는 불 `Or`가 없다. 그래서 Qwen3-TTS 코드 예측 그래프의 샘플링 부분에 있는
//! `Or` 15개가 CPU로 떨어지고, 프레임마다 GPU와 CPU를 15번 오간다. 바꾸면 코드 예측 그래프 전체가 GPU에 올라간다(GPU가 한가할 때 속도 차이는 작았다).
//! `Or(a, b)`를 `Cast(Max(Cast(a, float), Cast(b, float)), bool)`로 바꾼다. 결과는 같다.
//!
//! 모델 파일을 protobuf 수준에서 훑어 `ModelProto.graph(7).node(1)` 중 `op_type`이 `Or`인 노드만 새 노드 넷으로 갈아 끼우고,
//! 나머지 바이트(가중치 포함)는 그대로 복사한다. 하위 그래프(If, Loop 안)는 건드리지 않는다.

/// protobuf 와이어 타입
const VARINT: u64 = 0;
const I64: u64 = 1;
const LEN: u64 = 2;
const I32: u64 = 5;

/// ONNX `TensorProto.DataType`
const FLOAT: u64 = 1;
const BOOL: u64 = 9;

fn read_varint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*pos)?;
        *pos += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_len(out: &mut Vec<u8>, field: u64, data: &[u8]) {
    put_varint(out, field << 3 | LEN);
    put_varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

/// 메시지의 필드 하나: (번호, 와이어 타입, 필드 전체 바이트 범위, LEN이면 내용 범위)
struct Field {
    number: u64,
    start: usize,
    end: usize,
    body: Option<(usize, usize)>,
}

fn fields(b: &[u8]) -> Option<Vec<Field>> {
    let mut list = Vec::new();
    let mut pos = 0;
    while pos < b.len() {
        let start = pos;
        let key = read_varint(b, &mut pos)?;
        let (number, wire) = (key >> 3, key & 7);
        let body = match wire {
            VARINT => {
                read_varint(b, &mut pos)?;
                None
            }
            I64 => {
                pos += 8;
                None
            }
            I32 => {
                pos += 4;
                None
            }
            LEN => {
                let len = read_varint(b, &mut pos)? as usize;
                let body = (pos, pos.checked_add(len)?);
                pos = body.1;
                Some(body)
            }
            _ => return None,
        };
        if pos > b.len() {
            return None;
        }
        list.push(Field { number, start, end: pos, body });
    }
    Some(list)
}

fn text<'a>(b: &'a [u8], f: &Field) -> &'a [u8] {
    f.body.map(|(s, e)| &b[s..e]).unwrap_or_default()
}

/// NodeProto: input(1), output(2), name(3), op_type(4), attribute(5), domain(7)
fn node(op: &str, inputs: &[&str], output: &str, name: &str, to: Option<u64>) -> Vec<u8> {
    let mut n = Vec::new();
    for i in inputs {
        put_len(&mut n, 1, i.as_bytes());
    }
    put_len(&mut n, 2, output.as_bytes());
    put_len(&mut n, 3, name.as_bytes());
    put_len(&mut n, 4, op.as_bytes());
    if let Some(to) = to {
        let mut a = Vec::new();
        put_len(&mut a, 1, b"to");
        put_varint(&mut a, 3 << 3 | VARINT);
        put_varint(&mut a, to);
        put_varint(&mut a, 20 << 3 | VARINT);
        put_varint(&mut a, 2);
        put_len(&mut n, 5, &a);
    }
    n
}

/// `Or` 노드 하나를 같은 뜻의 노드 넷으로 바꾼다. `Or`가 아니면 None
fn rewrite_or(b: &[u8], index: usize) -> Option<Vec<Vec<u8>>> {
    let fs = fields(b)?;
    let op = fs.iter().find(|f| f.number == 4).map(|f| text(b, f))?;
    let domain = fs.iter().find(|f| f.number == 7).map(|f| text(b, f)).unwrap_or_default();
    if op != b"Or" || !(domain.is_empty() || domain == b"ai.onnx") {
        return None;
    }
    let inputs: Vec<&str> = fs.iter().filter(|f| f.number == 1).map(|f| std::str::from_utf8(text(b, f)).ok()).collect::<Option<_>>()?;
    let output = fs.iter().find(|f| f.number == 2).and_then(|f| std::str::from_utf8(text(b, f)).ok())?;
    let [a, c] = inputs[..] else { return None };
    let p = format!("toss_or_{index}");
    let (fa, fc, max) = (format!("{p}_a"), format!("{p}_b"), format!("{p}_max"));
    Some(vec![
        node("Cast", &[a], &fa, &format!("{p}_cast_a"), Some(FLOAT)),
        node("Cast", &[c], &fc, &format!("{p}_cast_b"), Some(FLOAT)),
        node("Max", &[&fa, &fc], &max, &format!("{p}_max"), None),
        node("Cast", &[&max], output, &format!("{p}_cast"), Some(BOOL)),
    ])
}

/// 모델에서 최상위 그래프의 `Or`를 바꾼 사본을 돌려준다. 바꿀 것이 없거나 모델을 읽을 수 없으면 None
pub fn replace_or(model: &[u8]) -> Option<Vec<u8>> {
    let top = fields(model)?;
    let graph = top.iter().find(|f| f.number == 7 && f.body.is_some())?;
    let (gs, ge) = graph.body?;
    let gb = &model[gs..ge];
    let mut new_graph = Vec::with_capacity(gb.len() + 4096);
    let mut replaced = 0;
    for f in fields(gb)? {
        match (f.number, f.body) {
            (1, Some((s, e))) => match rewrite_or(&gb[s..e], replaced) {
                Some(nodes) => {
                    replaced += 1;
                    for n in nodes {
                        put_len(&mut new_graph, 1, &n);
                    }
                }
                None => new_graph.extend_from_slice(&gb[f.start..f.end]),
            },
            _ => new_graph.extend_from_slice(&gb[f.start..f.end]),
        }
    }
    if replaced == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(model.len() + new_graph.len() - gb.len());
    for f in &top {
        if std::ptr::eq(f, graph) {
            put_len(&mut out, 7, &new_graph);
        } else {
            out.extend_from_slice(&model[f.start..f.end]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 입력 a, b(불 [4])를 `Or`로 합쳐 y를 내는 모델
    fn or_model() -> Vec<u8> {
        let value = |name: &str| {
            let mut dim = Vec::new();
            put_varint(&mut dim, 1 << 3 | VARINT);
            put_varint(&mut dim, 4);
            let mut shape = Vec::new();
            put_len(&mut shape, 1, &dim);
            let mut tensor = Vec::new();
            put_varint(&mut tensor, 1 << 3 | VARINT);
            put_varint(&mut tensor, BOOL);
            put_len(&mut tensor, 2, &shape);
            let mut ty = Vec::new();
            put_len(&mut ty, 1, &tensor);
            let mut v = Vec::new();
            put_len(&mut v, 1, name.as_bytes());
            put_len(&mut v, 2, &ty);
            v
        };
        let mut graph = Vec::new();
        put_len(&mut graph, 1, &node("Or", &["a", "b"], "y", "the_or", None));
        put_len(&mut graph, 2, b"g");
        put_len(&mut graph, 11, &value("a"));
        put_len(&mut graph, 11, &value("b"));
        put_len(&mut graph, 12, &value("y"));
        let mut opset = Vec::new();
        put_len(&mut opset, 1, b"");
        put_varint(&mut opset, 2 << 3 | VARINT);
        put_varint(&mut opset, 17);
        let mut model = Vec::new();
        put_varint(&mut model, 1 << 3 | VARINT);
        put_varint(&mut model, 8);
        put_len(&mut model, 7, &graph);
        put_len(&mut model, 8, &opset);
        model
    }

    fn run(model: &[u8]) -> Vec<bool> {
        let env = super::super::qwen3::environment().unwrap();
        let mut s = ort::session::Session::builder(&env).unwrap().commit_from_memory(model).unwrap();
        let a = ort::value::Tensor::from_array(([4usize], vec![true, true, false, false])).unwrap();
        let b = ort::value::Tensor::from_array(([4usize], vec![true, false, true, false])).unwrap();
        let out = s.run(ort::inputs!["a" => a, "b" => b]).unwrap();
        out["y"].try_extract_tensor::<bool>().unwrap().1.to_vec()
    }

    #[test]
    fn or_is_replaced_with_the_same_result() {
        let model = or_model();
        let patched = replace_or(&model).expect("Or가 바뀌어야 한다");
        assert_eq!(run(&model), vec![true, true, true, false]);
        assert_eq!(run(&patched), vec![true, true, true, false]);
        assert!(replace_or(&patched).is_none(), "바꾼 뒤에는 Or가 남지 않는다");
    }

    #[test]
    fn broken_bytes_are_left_alone() {
        assert!(replace_or(b"not a model").is_none());
        assert!(replace_or(&[]).is_none());
    }
}
