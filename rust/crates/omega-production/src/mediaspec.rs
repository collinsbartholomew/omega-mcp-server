//! Reading a media specification out of an ffprobe JSON document.
//!
//! This is the Rust port of `quality.MediaSpecFromProbe` in
//! `omega/internal/quality/controller.go`: the exporter and the asset
//! registration path both hand a finished file's ffprobe document
//! (`{"streams":[...],"format":{...}}`) to the quality rules, and the rules
//! need the dimensions, duration, frame rate and audio description out of it.

use omega_quality::MediaSpec;
use omega_settings::json::Json;

use crate::Error;

/// Reads a [`MediaSpec`] out of the document `Assembler::get_media_info`
/// returns.
pub fn media_spec_from_probe(document: &Json) -> Result<MediaSpec, Error> {
    let Some(streams) = document.get("streams") else {
        return Err(Error::new("media metadata has no streams"));
    };
    let Json::Array(streams) = streams else {
        return Err(Error::new("media metadata has no streams"));
    };

    let mut spec = MediaSpec::default();
    for stream in streams {
        match stream.get("codec_type").and_then(Json::as_str) {
            Some("video") => {
                spec.width = to_int(stream.get("width"));
                spec.height = to_int(stream.get("height"));
                spec.fps = parse_fraction(field_string(stream.get("r_frame_rate")));
                if spec.fps == 0.0 {
                    spec.fps = parse_fraction(field_string(stream.get("avg_frame_rate")));
                }
                if spec.duration_sec == 0.0 {
                    spec.duration_sec = to_float(stream.get("duration"));
                }
            }
            Some("audio") => {
                spec.has_audio = true;
                spec.audio_channels = to_int(stream.get("channels"));
                spec.sample_rate = to_int(stream.get("sample_rate"));
            }
            _ => {}
        }
    }
    if spec.duration_sec == 0.0
        && let Some(format) = document.get("format")
    {
        spec.duration_sec = to_float(format.get("duration"));
    }
    Ok(spec)
}

/// A stream field as text, the way ffprobe writes strings and numbers.
fn field_string(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(text)) => text.clone(),
        Some(Json::Number(number)) => number.clone(),
        _ => String::new(),
    }
}

/// A stream field as a whole number, truncating the way Go's `int(float64)`
/// does.
fn to_int(value: Option<&Json>) -> i32 {
    to_float(value) as i32
}

/// A stream field as a float: numbers directly, strings parsed, anything else
/// absent.
fn to_float(value: Option<&Json>) -> f64 {
    match value {
        Some(Json::Number(number)) => number.parse().unwrap_or(0.0),
        Some(Json::String(text)) => text.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Reads "30000/1001" the way ffprobe writes frame rates.
fn parse_fraction(value: String) -> f64 {
    let value = value.trim();
    if value.is_empty() {
        return 0.0;
    }
    let Some((num, den)) = value.split_once('/') else {
        return value.parse().unwrap_or(0.0);
    };
    let num: f64 = num.trim().parse().unwrap_or(0.0);
    let den: f64 = den.trim().parse().unwrap_or(0.0);
    if den == 0.0 {
        return 0.0;
    }
    num / den
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_settings::json::parse;

    fn document(text: &str) -> Json {
        parse(text.as_bytes()).expect("a valid document")
    }

    #[test]
    fn a_video_document_becomes_a_spec() {
        let spec = media_spec_from_probe(&document(
            r#"{"streams":[
                {"codec_type":"video","width":1920,"height":1080,"r_frame_rate":"25/1","duration":"4.000000"},
                {"codec_type":"audio","channels":2,"sample_rate":48000}
            ],"format":{"duration":"4.040000"}}"#,
        ))
        .expect("a valid document");
        assert_eq!(spec.width, 1920);
        assert_eq!(spec.height, 1080);
        assert!((spec.fps - 25.0).abs() < 1e-9);
        assert!((spec.duration_sec - 4.0).abs() < 1e-9);
        assert!(spec.has_audio);
        assert_eq!(spec.audio_channels, 2);
        assert_eq!(spec.sample_rate, 48000);
    }

    #[test]
    fn the_format_duration_fills_in_a_stream_without_one() {
        let spec = media_spec_from_probe(&document(
            r#"{"streams":[{"codec_type":"video","width":640,"height":360}],"format":{"duration":"12.5"}}"#,
        ))
        .expect("a valid document");
        assert!((spec.duration_sec - 12.5).abs() < 1e-9);
        assert!(!spec.has_audio);
    }

    #[test]
    fn the_average_rate_fills_in_an_unreadable_rate() {
        let spec = media_spec_from_probe(&document(
            r#"{"streams":[{"codec_type":"video","r_frame_rate":"0/0","avg_frame_rate":"30000/1001"}]}"#,
        ))
        .expect("a valid document");
        assert!((spec.fps - 29.97).abs() < 0.01);
    }

    #[test]
    fn a_document_without_streams_is_an_error() {
        assert!(media_spec_from_probe(&document(r#"{"format":{"duration":"1.0"}}"#)).is_err());
    }
}
