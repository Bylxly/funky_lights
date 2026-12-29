//! Manual mode for aiming the lamps: steady white light, no audio, no engine.

use fl_config::Fixture;
use fl_dmx::DmxController;
use std::io::{self, BufRead, Write};
use std::thread::sleep;
use std::time::Duration;

/// Long enough for the sender thread to put the last change on the wire.
const LAST_FRAME: Duration = Duration::from_millis(150);

const HELP: &str = "Enter = nächste Lampe | 1 3 = nur diese Lampen | alle | aus | q = beenden";

#[derive(Debug, PartialEq)]
enum Command {
    Next,
    Only(Vec<usize>),
    All,
    Off,
    Quit,
}

/// Runs until `q` or the end of the input, then turns the lamps off.
pub fn run(mut controller: DmxController, fixtures: &[Fixture]) -> io::Result<()> {
    let mut lit: Vec<usize> = (0..fixtures.len()).collect();
    show(&mut controller, fixtures, &lit);
    controller.start_send();

    println!("Manueller Modus\n{HELP}");
    let mut lines = io::stdin().lock().lines();
    loop {
        print!("An: {} > ", describe(fixtures, &lit));
        io::stdout().flush()?;
        let Some(line) = lines.next() else { break };
        match parse(&line?, fixtures.len()) {
            Ok(Command::Quit) => break,
            Ok(command) => {
                lit = apply(command, &lit, fixtures.len());
                show(&mut controller, fixtures, &lit);
            }
            Err(err) => println!("{err}\n{HELP}"),
        }
    }

    controller.clear();
    sleep(LAST_FRAME);
    controller.stop_send();
    Ok(())
}

/// Lamps are numbered from 1 as in the config; the result holds indices from 0.
fn parse(line: &str, count: usize) -> Result<Command, String> {
    match line.trim().to_lowercase().as_str() {
        "" => Ok(Command::Next),
        "alle" => Ok(Command::All),
        "aus" => Ok(Command::Off),
        "q" => Ok(Command::Quit),
        numbers => numbers
            .split_whitespace()
            .map(|word| match word.parse::<usize>() {
                Ok(number) if (1..=count).contains(&number) => Ok(number - 1),
                Ok(number) => Err(format!("Lampe {number} gibt es nicht (1 bis {count})")),
                Err(_) => Err(format!("Unbekannte Eingabe '{word}'")),
            })
            .collect::<Result<_, _>>()
            .map(Command::Only),
    }
}

/// `Next` moves on from a single lit lamp and otherwise starts at the first.
fn apply(command: Command, lit: &[usize], count: usize) -> Vec<usize> {
    match command {
        Command::Next if count == 0 => Vec::new(),
        Command::Next => match lit {
            [lamp] => vec![(lamp + 1) % count],
            _ => vec![0],
        },
        Command::Only(lamps) => lamps,
        Command::All => (0..count).collect(),
        Command::Off | Command::Quit => Vec::new(),
    }
}

fn show(controller: &mut DmxController, fixtures: &[Fixture], lit: &[usize]) {
    for (index, fixture) in fixtures.iter().enumerate() {
        for (channel, value) in channel_values(fixture, lit.contains(&index)) {
            controller.set_channel(channel, value);
        }
    }
}

/// DMX channels of one lamp: white at full when lit, everything else at its default.
fn channel_values(fixture: &Fixture, on: bool) -> Vec<(usize, u8)> {
    fixture
        .get_profile()
        .channels()
        .iter()
        .map(|channel| {
            let value = match channel.name.as_str() {
                "dimmer" | "white" => if on { 255 } else { 0 },
                _ => channel.default,
            };
            (fixture.get_start_address() as usize + channel.offset as usize, value)
        })
        .collect()
}

fn describe(fixtures: &[Fixture], lit: &[usize]) -> String {
    if lit.is_empty() {
        return "keine".into();
    }
    let labels: Vec<_> = lit.iter().map(|&index| fixtures[index].label.as_str()).collect();
    labels.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use fl_config::loader::load_fixture_config;
    use std::path::Path;

    #[test]
    fn reads_every_command() {
        assert_eq!(parse("", 4), Ok(Command::Next));
        assert_eq!(parse(" Alle ", 4), Ok(Command::All));
        assert_eq!(parse("aus", 4), Ok(Command::Off));
        assert_eq!(parse("q", 4), Ok(Command::Quit));
        assert_eq!(parse("1 4", 4), Ok(Command::Only(vec![0, 3])));
    }

    #[test]
    fn rejects_unknown_lamps_and_words() {
        assert!(parse("0", 4).is_err());
        assert!(parse("5", 4).unwrap_err().contains('5'));
        assert!(parse("1 foo", 4).unwrap_err().contains("foo"));
    }

    #[test]
    fn next_steps_through_the_lamps_one_by_one() {
        let mut lit = vec![0, 1, 2];
        let mut seen = Vec::new();
        for _ in 0..4 {
            lit = apply(Command::Next, &lit, 3);
            seen.push(lit.clone());
        }
        assert_eq!(seen, [[0], [1], [2], [0]]);
    }

    #[test]
    fn a_lit_lamp_of_the_real_config_shows_only_white() {
        let (_, fixtures) = load_fixture_config(Path::new("config/fixtures.toml")).unwrap();
        let expected = |values: [u8; 8]| (9..17).zip(values).collect::<Vec<_>>();
        assert_eq!(channel_values(&fixtures[1], true), expected([255, 0, 0, 0, 255, 0, 0, 0]));
        assert_eq!(channel_values(&fixtures[1], false), expected([0; 8]));
    }
}
