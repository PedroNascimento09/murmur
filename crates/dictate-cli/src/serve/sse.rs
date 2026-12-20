// SPDX-License-Identifier: AGPL-3.0-only
use crate::serve::http::{Stream, SECURITY_HEADERS};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

pub fn stream<T>(
    stream: &mut dyn Stream,
    events: Receiver<T>,
    render: impl Fn(&T) -> (String, bool),
) -> Result<bool, String> {
    stream
        .write_all(
            format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n{SECURITY_HEADERS}Connection: close\r\n\r\n").as_bytes(),
        )
        .map_err(|error| error.to_string())?;
    let mut delivered = false;
    loop {
        match events.recv_timeout(Duration::from_secs(15)) {
            Ok(event) => {
                let (payload, terminal) = render(&event);
                if stream
                    .write_all(format!("data: {payload}\n\n").as_bytes())
                    .is_err()
                {
                    break;
                }
                let _ = stream.flush();
                if terminal {
                    delivered = true;
                    break;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if stream.write_all(b": keep-alive\n\n").is_err() {
                    break;
                }
                let _ = stream.flush();
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(delivered)
}

#[cfg(test)]
mod tests {
    use super::stream;
    use std::io::{self, Read, Write};
    use std::sync::mpsc;

    struct ClosedAfterHeaders {
        writes: usize,
    }

    impl Read for ClosedAfterHeaders {
        fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
    }

    impl Write for ClosedAfterHeaders {
        fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
            self.writes += 1;
            if self.writes == 1 {
                Ok(buffer.len())
            } else {
                Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed"))
            }
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_closed_client_reports_that_no_terminal_event_was_delivered() {
        let (sender, receiver) = mpsc::channel();
        sender
            .send(("token".to_string(), false))
            .expect("send event");
        let mut sink = ClosedAfterHeaders { writes: 0 };
        let result = stream(&mut sink, receiver, |event| (event.0.clone(), event.1));
        assert_eq!(result, Ok(false));
    }

    #[test]
    fn a_terminal_event_reports_delivery() {
        let (sender, receiver) = mpsc::channel();
        sender.send(("done".to_string(), true)).expect("send event");
        let mut out = io::Cursor::new(Vec::new());
        let result = stream(&mut out, receiver, |event| (event.0.clone(), event.1));
        assert_eq!(result, Ok(true));
        assert!(String::from_utf8(out.into_inner())
            .expect("utf8")
            .contains("data: done"));
    }
}
