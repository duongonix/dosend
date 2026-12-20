//! Small bounded HTTP/1.1 framing shared by control JSON and streamed binary bodies.
use crate::domain::request::RequestError;
use std::io::{Read, Write};

pub const MAX_HEADER: usize = 2048;

pub struct Head {
    pub start: String,
    pub content_type: Option<String>,
    pub rejection_reason: Option<String>,
    pub authorization: Option<String>,
    pub pin_challenge: Option<String>,
    pub pin_proof: Option<String>,
    pub content_length: Option<u64>,
    pub file_length: Option<u64>,
    pub segment_size: Option<u64>,
    pub segment_index: Option<u32>,
    pub segment_offset: Option<u64>,
    pub segment_length: Option<u64>,
    pub file_hash: Option<String>,
    pub keep_alive: bool,
    pub prefix: Vec<u8>,
}

pub struct Message {
    pub start: String,
    pub content_type: Option<String>,
    pub rejection_reason: Option<String>,
    pub keep_alive: bool,
    pub body: Vec<u8>,
}

pub fn read_head(stream: &mut impl Read, max_body: u64) -> Result<Head, RequestError> {
    let mut bytes = Vec::with_capacity(1024);
    let mut chunk = [0_u8; 1024];
    let end = loop {
        let n = stream.read(&mut chunk).map_err(super::client::io_error)?;
        if n == 0 {
            return Err(RequestError::InvalidRequest);
        }
        bytes.extend_from_slice(&chunk[..n]);
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            if end > MAX_HEADER {
                return Err(RequestError::InvalidRequest);
            }
            break end;
        }
        if bytes.len() > MAX_HEADER {
            return Err(RequestError::InvalidRequest);
        }
    };
    let header = std::str::from_utf8(&bytes[..end]).map_err(|_| RequestError::InvalidRequest)?;
    let mut lines = header.split("\r\n");
    let start = lines.next().ok_or(RequestError::InvalidRequest)?.to_owned();
    let mut content_length = None;
    let mut content_type = None;
    let mut rejection_reason = None;
    let mut authorization = None;
    let mut pin_challenge = None;
    let mut pin_proof = None;
    let mut file_length = None;
    let mut segment_size = None;
    let mut segment_index = None;
    let mut segment_offset = None;
    let mut segment_length = None;
    let mut file_hash = None;
    let mut connection = None;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(RequestError::InvalidRequest)?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => set_once(&mut content_length, parse_length(value)?)?,
            "content-type" => set_once(&mut content_type, value.to_owned())?,
            "x-dosend-rejection"
                if value.len() <= 32
                    && value.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') =>
            {
                set_once(&mut rejection_reason, value.to_owned())?
            }
            "authorization" => set_once(&mut authorization, value.to_owned())?,
            "x-dosend-pin-challenge" if value.len() <= 36 => {
                set_once(&mut pin_challenge, value.to_owned())?
            }
            "x-dosend-pin-proof" if value.len() <= 64 => {
                set_once(&mut pin_proof, value.to_owned())?
            }
            "x-dosend-pin-challenge" | "x-dosend-pin-proof" => {
                return Err(RequestError::InvalidRequest);
            }
            "x-dosend-file-length" => set_once(&mut file_length, parse_length(value)?)?,
            "x-dosend-segment-size" => set_once(&mut segment_size, parse_length(value)?)?,
            "x-dosend-segment-index" => set_once(
                &mut segment_index,
                value
                    .parse::<u32>()
                    .map_err(|_| RequestError::InvalidRequest)?,
            )?,
            "x-dosend-segment-offset" => set_once(&mut segment_offset, parse_length(value)?)?,
            "x-dosend-segment-length" => set_once(&mut segment_length, parse_length(value)?)?,
            "x-dosend-file-hash" if value.len() == 64 => {
                set_once(&mut file_hash, value.to_owned())?
            }
            "x-dosend-file-hash" => return Err(RequestError::InvalidRequest),
            "connection" => set_once(&mut connection, value.to_ascii_lowercase())?,
            "transfer-encoding" | "location" => return Err(RequestError::InvalidRequest),
            _ => {}
        }
    }
    if content_length.is_some_and(|length| length > max_body) {
        return Err(RequestError::InvalidRequest);
    }
    if content_length.is_none() && !start.starts_with("GET ") {
        return Err(RequestError::InvalidRequest);
    }
    if connection
        .as_deref()
        .is_some_and(|value| value != "close" && value != "keep-alive")
    {
        return Err(RequestError::InvalidRequest);
    }
    let keep_alive = connection.as_deref() == Some("keep-alive");
    let prefix = bytes.split_off(end + 4);
    if content_length.is_some_and(|length| prefix.len() as u64 > length) {
        return Err(RequestError::InvalidRequest);
    }
    Ok(Head {
        start,
        content_type,
        rejection_reason,
        authorization,
        pin_challenge,
        pin_proof,
        content_length,
        file_length,
        segment_size,
        segment_index,
        segment_offset,
        segment_length,
        file_hash,
        keep_alive,
        prefix,
    })
}

pub fn read_body(
    stream: &mut impl Read,
    head: Head,
    max_body: usize,
) -> Result<Message, RequestError> {
    let length = head
        .content_length
        .map(usize::try_from)
        .transpose()
        .map_err(|_| RequestError::InvalidRequest)?
        .unwrap_or_default();
    if length > max_body || head.prefix.len() > length {
        return Err(RequestError::InvalidRequest);
    }
    let mut body = Vec::with_capacity(length);
    body.extend_from_slice(&head.prefix);
    while body.len() < length {
        let remaining = (length - body.len()).min(1024);
        let mut chunk = [0_u8; 1024];
        let read = stream
            .read(&mut chunk[..remaining])
            .map_err(super::client::io_error)?;
        if read == 0 {
            return Err(RequestError::InvalidRequest);
        }
        body.extend_from_slice(&chunk[..read]);
    }
    Ok(Message {
        start: head.start,
        content_type: head.content_type,
        rejection_reason: head.rejection_reason,
        keep_alive: head.keep_alive,
        body,
    })
}

pub struct BodyReader<'a, R> {
    prefix: &'a [u8],
    offset: usize,
    stream: &'a mut R,
}

impl<'a, R> BodyReader<'a, R> {
    pub fn new(prefix: &'a [u8], stream: &'a mut R) -> Self {
        Self {
            prefix,
            offset: 0,
            stream,
        }
    }
}

impl<R: Read> Read for BodyReader<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.offset < self.prefix.len() {
            let length = (self.prefix.len() - self.offset).min(buffer.len());
            buffer[..length].copy_from_slice(&self.prefix[self.offset..self.offset + length]);
            self.offset += length;
            Ok(length)
        } else {
            self.stream.read(buffer)
        }
    }
}

pub fn read(stream: &mut impl Read, max_body: usize) -> Result<Message, RequestError> {
    let head = read_head(stream, max_body as u64)?;
    read_body(stream, head, max_body)
}

fn parse_length(value: &str) -> Result<u64, RequestError> {
    value
        .parse::<u64>()
        .map_err(|_| RequestError::InvalidRequest)
}

fn set_once<T>(slot: &mut Option<T>, value: T) -> Result<(), RequestError> {
    if slot.replace(value).is_some() {
        return Err(RequestError::InvalidRequest);
    }
    Ok(())
}

pub fn response(status: &str, body: &[u8]) -> Vec<u8> {
    let mut message = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n", body.len()).into_bytes();
    message.extend_from_slice(body);
    message
}

pub fn enable_keep_alive(response: &mut Vec<u8>) {
    const CLOSE: &[u8] = b"Connection: close\r\n";
    if let Some(start) = response
        .windows(CLOSE.len())
        .position(|window| window == CLOSE)
    {
        response.splice(start + 12..start + 17, b"keep-alive".iter().copied());
    }
}

pub fn write_response(
    stream: &mut (impl Write + ?Sized),
    status: &str,
    body: &[u8],
) -> std::io::Result<()> {
    stream.write_all(&response(status, body))?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::{BodyReader, enable_keep_alive, read, read_body, read_head, response};

    #[test]
    fn rejects_unbounded_and_ambiguous_framing() {
        for message in [
            "POST / HTTP/1.1\r\nContent-Length: 99999999\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 0\r\nContent-Length: 0\r\n\r\n",
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nx",
        ] {
            assert!(read(&mut message.as_bytes(), 4096).is_err());
        }
    }

    #[test]
    fn keep_alive_requires_an_explicit_supported_header_and_response_permission() {
        let request = b"GET /v1/device/info HTTP/1.1\r\nConnection: keep-alive\r\n\r\n";
        assert!(read_head(&mut request.as_slice(), 1024).unwrap().keep_alive);
        let request = b"GET /v1/device/info HTTP/1.1\r\nConnection: close\r\n\r\n";
        assert!(!read_head(&mut request.as_slice(), 1024).unwrap().keep_alive);
        let mut response = response("200 OK", b"{}");
        enable_keep_alive(&mut response);
        assert!(
            response
                .windows(24)
                .any(|header| header == b"Connection: keep-alive\r\n")
        );
        let request = b"GET /v1/device/info HTTP/1.1\r\nConnection: keep-alive, close\r\n\r\n";
        assert!(read_head(&mut request.as_slice(), 1024).is_err());
    }

    #[test]
    fn stream_body_retains_bytes_read_with_the_headers() {
        let mut wire = b"PUT /upload HTTP/1.1\r\nContent-Length: 7\r\n\r\nabc".as_slice();
        let head = read_head(&mut wire, 1024).unwrap();
        let mut body = BodyReader::new(&head.prefix, &mut wire);
        let mut output = Vec::new();
        std::io::Read::read_to_end(&mut body, &mut output).unwrap();
        assert_eq!(output, b"abc");
        let mut tail = b"defg".as_slice();
        let head = super::Head {
            start: "PUT /upload HTTP/1.1".into(),
            content_type: None,
            rejection_reason: None,
            authorization: None,
            pin_challenge: None,
            pin_proof: None,
            content_length: Some(4),
            file_length: None,
            segment_size: None,
            segment_index: None,
            segment_offset: None,
            segment_length: None,
            file_hash: None,
            keep_alive: false,
            prefix: Vec::new(),
        };
        let message = read_body(&mut tail, head, 4).unwrap();
        assert_eq!(message.body, b"defg");
    }
}
