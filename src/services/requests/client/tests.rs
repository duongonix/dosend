use super::*;

#[test]
fn recipient_rejection_preserves_the_error_instead_of_claiming_malformed_response() {
    for expected in [
        RequestError::InvalidRequest,
        RequestError::StorageUnavailable,
        RequestError::PolicyRejected,
        RequestError::PinUnsupported,
    ] {
        let response = http::Message {
            start: "HTTP/1.1 400 Bad Request".into(),
            content_type: Some("application/json".into()),
            rejection_reason: None,
            keep_alive: false,
            body: serde_json::to_vec(&ErrorResponse { error: expected }).unwrap(),
        };
        assert_eq!(decode_response::<RequestAck>(response), Err(expected));
    }
}

#[test]
fn malformed_ack_and_error_payloads_remain_rejected() {
    for start in ["HTTP/1.1 200 OK", "HTTP/1.1 400 Bad Request"] {
        let response = http::Message {
            start: start.into(),
            content_type: Some("application/json".into()),
            rejection_reason: None,
            keep_alive: false,
            body: b"{}".to_vec(),
        };
        assert_eq!(
            decode_response::<RequestAck>(response),
            Err(RequestError::InvalidResponse)
        );
    }
}

#[test]
fn diagnostic_header_is_backward_compatible_and_classifies_known_rejections() {
    for (reason, expected) in [
        ("clock_future", RequestError::ClockSkew),
        ("metadata_json", RequestError::IncompatibleMetadata),
        ("item_metadata", RequestError::InvalidRequest),
    ] {
        let body = serde_json::to_vec(&ErrorResponse {
            error: RequestError::InvalidRequest,
        })
        .unwrap();
        let wire = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\nContent-Type: application/json\r\nX-Dosend-Rejection: {reason}\r\n\r\n",
            body.len()
        );
        let mut bytes = wire.into_bytes();
        bytes.extend_from_slice(&body);
        let response = http::read(&mut bytes.as_slice(), 1024).unwrap();
        assert_eq!(decode_response::<RequestAck>(response), Err(expected));
        assert_eq!(
            serde_json::from_slice::<ErrorResponse>(&body)
                .unwrap()
                .error,
            RequestError::InvalidRequest,
            "legacy JSON schema must stay unchanged"
        );
    }
}
