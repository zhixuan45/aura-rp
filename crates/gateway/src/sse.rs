use std::pin::Pin;

use mellowlight_core_types::{ChatChunk, CoreError, CoreResult};
use bytes::Bytes;
use futures::{Stream, StreamExt};

pub fn byte_stream_to_sse_chunks<S, F>(
    byte_stream: S,
    mut parse_line: F,
) -> Pin<Box<dyn Stream<Item = CoreResult<ChatChunk>> + Send>>
where
    S: Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    F: FnMut(&str) -> CoreResult<Option<ChatChunk>> + Send + 'static,
{
    let stream = async_stream_lines(byte_stream, move |line| parse_line(line));
    Box::pin(stream)
}

fn async_stream_lines<S, F>(
    byte_stream: S,
    parse_line: F,
) -> impl Stream<Item = CoreResult<ChatChunk>> + Send
where
    S: Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    F: FnMut(&str) -> CoreResult<Option<ChatChunk>> + Send + 'static,
{
    struct State<S, F> {
        inner: S,
        buffer: String,
        pending: Vec<CoreResult<ChatChunk>>,
        parse_line: F,
        finished: bool,
    }

    let state = State {
        inner: Box::pin(byte_stream),
        buffer: String::new(),
        pending: Vec::new(),
        parse_line,
        finished: false,
    };

    futures::stream::unfold(state, |mut state| async move {
        loop {
            if !state.pending.is_empty() {
                let next = state.pending.remove(0);
                return Some((next, state));
            }
            if state.finished {
                return None;
            }

            match state.inner.next().await {
                Some(Ok(bytes)) => {
                    let text = String::from_utf8_lossy(&bytes);
                    state.buffer.push_str(&text);

                    while let Some(pos) = state.buffer.find('\n') {
                        let line = state.buffer[..pos].trim_end_matches('\r').to_string();
                        state.buffer.drain(..=pos);
                        if !line.is_empty() {
                            match (state.parse_line)(&line) {
                                Ok(Some(chunk)) => state.pending.push(Ok(chunk)),
                                Ok(None) => {}
                                Err(err) => state.pending.push(Err(err)),
                            }
                        }
                    }
                }
                Some(Err(err)) => {
                    state.finished = true;
                    let mapped = if err.is_timeout() {
                        CoreError::Timeout(err.to_string())
                    } else {
                        CoreError::Gateway(err.to_string())
                    };
                    return Some((Err(mapped), state));
                }
                None => {
                    state.finished = true;
                    let trailing = state.buffer.trim();
                    if !trailing.is_empty() {
                        match (state.parse_line)(trailing) {
                            Ok(Some(chunk)) => state.pending.push(Ok(chunk)),
                            Ok(None) => {}
                            Err(err) => state.pending.push(Err(err)),
                        }
                    }
                    state.buffer.clear();
                    if state.pending.is_empty() {
                        return None;
                    }
                }
            }
        }
    })
}
