//! Blocking client for the Aequalis service pipe.
//!
//! Deliberately small: connect, send one request line, read one response line.
//! The caller (Tauri command layer) decides when to reconnect.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};

use aequalis_ipc::{ApiError, Request, Response, PIPE_PATH};
use serde::de::DeserializeOwned;
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("api {code}: {message}")]
    Api { code: String, message: String },
    #[error("protocol: {0}")]
    Protocol(String),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

pub struct Client {
    writer: File,
    reader: BufReader<File>,
    next_id: u64,
}

impl Client {
    pub fn connect() -> Result<Self, ClientError> {
        let file = OpenOptions::new().read(true).write(true).open(PIPE_PATH)?;
        let reader = BufReader::new(file.try_clone()?);
        Ok(Self {
            writer: file,
            reader,
            next_id: 1,
        })
    }

    pub fn call<T: DeserializeOwned>(&mut self, cmd: &str, args: Value) -> Result<T, ClientError> {
        let id = self.next_id;
        self.next_id += 1;

        let mut frame = serde_json::to_vec(&Request::new(id, cmd, args))?;
        frame.push(b'\n');
        self.writer.write_all(&frame)?;
        self.writer.flush()?;

        let mut line = String::new();
        let read = self.reader.read_line(&mut line)?;
        if read == 0 {
            return Err(ClientError::Protocol("service closed the pipe".to_string()));
        }

        let response: Response = serde_json::from_str(&line)?;
        if !response.ok {
            let error = response.error.unwrap_or(ApiError {
                code: "UNKNOWN".to_string(),
                message: "service returned an error".to_string(),
            });
            return Err(ClientError::Api {
                code: error.code,
                message: error.message,
            });
        }

        let data = response.data.unwrap_or(Value::Null);
        Ok(serde_json::from_value(data)?)
    }

    pub fn ping(&mut self) -> Result<(), ClientError> {
        let _: Value = self.call("ping", Value::Object(Default::default()))?;
        Ok(())
    }
}
