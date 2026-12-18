//! Path data (`d` attribute) parsing and serialization.

use crate::types::*;

use super::{ParseError, Result};

struct PathScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathScanner<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    fn skip_separators(&mut self) {
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() || byte == b',' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn next_command(&mut self) -> Result<Option<u8>> {
        self.skip_separators();
        let Some(byte) = self.peek() else {
            return Ok(None);
        };
        if byte.is_ascii_alphabetic() {
            self.pos += 1;
            Ok(Some(byte))
        } else {
            Err(ParseError::Parse(format!(
                "Unexpected character '{}' in path data",
                byte as char
            )))
        }
    }

    fn at_command_or_end(&mut self) -> bool {
        self.skip_separators();
        match self.peek() {
            None => true,
            Some(byte) => byte.is_ascii_alphabetic(),
        }
    }

    fn parse_number(&mut self) -> Result<f32> {
        self.skip_separators();
        let start = self.pos;

        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }

        let mut mantissa_digits = 0usize;
        while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
            self.pos += 1;
            mantissa_digits += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
                self.pos += 1;
                mantissa_digits += 1;
            }
        }

        if mantissa_digits == 0 {
            return Err(ParseError::Parse("Invalid number in path data".to_string()));
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let mut exponent_digits = 0usize;
            while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
                self.pos += 1;
                exponent_digits += 1;
            }
            if exponent_digits == 0 {
                return Err(ParseError::Parse(
                    "Invalid exponent in path data".to_string(),
                ));
            }
        }

        let token = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| ParseError::Parse("Invalid number in path data".to_string()))?;
        token
            .parse::<f32>()
            .map_err(|_| ParseError::Parse("Invalid number in path data".to_string()))
    }

    fn parse_flag(&mut self) -> Result<bool> {
        self.skip_separators();
        match self.bump() {
            Some(b'0') => Ok(false),
            Some(b'1') => Ok(true),
            Some(other) => Err(ParseError::Parse(format!(
                "Invalid arc flag '{}' in path data",
                other as char
            ))),
            None => Err(ParseError::Parse(
                "Missing arc flag in path data".to_string(),
            )),
        }
    }
}

pub(crate) fn missing_parameters(command: u8) -> ParseError {
    ParseError::Parse(format!(
        "Command '{}' is missing parameters",
        command as char
    ))
}

pub fn parse_path_data(s: &str) -> Result<PathData> {
    let mut commands = Vec::new();
    let mut scanner = PathScanner::new(s);

    while let Some(command) = scanner.next_command()? {
        let relative = command.is_ascii_lowercase();
        let upper = command.to_ascii_uppercase();

        match upper {
            b'M' => {
                let mut first = true;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    if first {
                        commands.push(PathCommand::Move { x, y, relative });
                        first = false;
                    } else {
                        commands.push(PathCommand::Line { x, y, relative });
                    }
                }
                if first {
                    return Err(missing_parameters(upper));
                }
            }
            b'L' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Line { x, y, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'H' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    commands.push(PathCommand::Horizontal { x, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'V' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Vertical { y, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'C' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x1 = scanner.parse_number()?;
                    let y1 = scanner.parse_number()?;
                    let x2 = scanner.parse_number()?;
                    let y2 = scanner.parse_number()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Curve {
                        x1,
                        y1,
                        x2,
                        y2,
                        x,
                        y,
                        relative,
                    });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'S' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x2 = scanner.parse_number()?;
                    let y2 = scanner.parse_number()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::SmoothCurve {
                        x2,
                        y2,
                        x,
                        y,
                        relative,
                    });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'Q' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x1 = scanner.parse_number()?;
                    let y1 = scanner.parse_number()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Quadratic {
                        x1,
                        y1,
                        x,
                        y,
                        relative,
                    });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'T' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::SmoothQuadratic { x, y, relative });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'A' => {
                let mut any = false;
                while !scanner.at_command_or_end() {
                    let rx = scanner.parse_number()?;
                    let ry = scanner.parse_number()?;
                    let x_axis_rotation = scanner.parse_number()?;
                    let large_arc = scanner.parse_flag()?;
                    let sweep = scanner.parse_flag()?;
                    let x = scanner.parse_number()?;
                    let y = scanner.parse_number()?;
                    commands.push(PathCommand::Arc {
                        rx,
                        ry,
                        x_axis_rotation,
                        large_arc,
                        sweep,
                        x,
                        y,
                        relative,
                    });
                    any = true;
                }
                if !any {
                    return Err(missing_parameters(upper));
                }
            }
            b'Z' => commands.push(PathCommand::Close),
            _ => {
                return Err(ParseError::Parse(format!(
                    "Unknown path command: {}",
                    upper as char
                )));
            }
        }
    }

    Ok(PathData {
        commands,
        raw: Some(s.to_string()),
    })
}

pub fn path_data_to_string(data: &PathData) -> String {
    let mut s = String::new();
    for cmd in &data.commands {
        match cmd {
            PathCommand::Move { x, y, relative } => {
                let c = if *relative { 'm' } else { 'M' };
                s.push_str(&format!("{} {} {}", c, x, y));
            }
            PathCommand::Line { x, y, relative } => {
                let c = if *relative { 'l' } else { 'L' };
                s.push_str(&format!("{} {} {}", c, x, y));
            }
            PathCommand::Horizontal { x, relative } => {
                let c = if *relative { 'h' } else { 'H' };
                s.push_str(&format!("{} {}", c, x));
            }
            PathCommand::Vertical { y, relative } => {
                let c = if *relative { 'v' } else { 'V' };
                s.push_str(&format!("{} {}", c, y));
            }
            PathCommand::Curve {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 'c' } else { 'C' };
                s.push_str(&format!("{} {} {} {} {} {} {}", c, x1, y1, x2, y2, x, y));
            }
            PathCommand::SmoothCurve {
                x2,
                y2,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 's' } else { 'S' };
                s.push_str(&format!("{} {} {} {} {}", c, x2, y2, x, y));
            }
            PathCommand::Quadratic {
                x1,
                y1,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 'q' } else { 'Q' };
                s.push_str(&format!("{} {} {} {} {}", c, x1, y1, x, y));
            }
            PathCommand::SmoothQuadratic { x, y, relative } => {
                let c = if *relative { 't' } else { 'T' };
                s.push_str(&format!("{} {} {}", c, x, y));
            }
            PathCommand::Arc {
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
                relative,
            } => {
                let c = if *relative { 'a' } else { 'A' };
                s.push_str(&format!(
                    "{} {} {} {} {} {} {} {}",
                    c,
                    rx,
                    ry,
                    x_axis_rotation,
                    if *large_arc { 1 } else { 0 },
                    if *sweep { 1 } else { 0 },
                    x,
                    y
                ));
            }
            PathCommand::Close => s.push('Z'),
        }
        s.push(' ');
    }
    s.trim().to_string()
}
