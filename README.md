# LMU Chat

Reads Le Mans Ultimate's in-game chat aloud, and lets you reply by voice with a
wheel button. Rewritten in Rust: one file, with speech recognition built in
(whisper.cpp), so there's no Python and nothing to pip install.

<p align="center">
  <img src="docs/lmu-chat.png" width="460" alt="LMU Chat in practice mode">
</p>

## Getting it

There's no ready-made download here yet, so it's built from source. You need
[Rust](https://rustup.rs), then:

```sh
sudo apt install build-essential cmake clang espeak-ng
git clone https://github.com/djpek/LMU-Chat
cd LMU-Chat
cargo build --release
./target/release/lmu-chat
```

## Running it

    ./target/release/lmu-chat

`--demo` is practice mode: pretend messages arrive, and nothing you send goes
anywhere.

The first time:

1. **Pick the talk button**: press the button on your wheel you'll hold to talk.
2. **Get the speech model**: a one-time download (base is 142 MB). It runs on
   your CPU, nothing leaves your PC.
3. Put your in-game name under Sound > My name in chat, so your own messages
   aren't read back to you.

Your old settings from the Python version are picked up the first time, button
included.

## Replying by voice

Hold the talk button, say **"reply, on my way"**, let go. It reads back what it
heard; **tap** the button within a few seconds to send, or do nothing and it's
dropped. Say "cancel" to drop it straight away. Anything that doesn't start with
the trigger word is ignored, so you can still talk to the crew chief on the same
button; the chief is muted for a few seconds while you speak so it doesn't talk
over you (works with CrewChief and PitChief).

Set the trigger word to nothing to send everything you say, and turn off "Read
it back" to send without the tap.

## Voices

espeak-ng is used out of the box (`sudo apt install espeak-ng` if the window
says it's missing). For a much more natural voice, install the `piper` program
and choose Piper in Sound; the voice is downloaded the first time.

## If the voice replies don't work

- "Test my voice" records 5 seconds and shows what it heard.
- Near silence: pick the right microphone in Sound. `./target/release/lmu-chat --mics`
  lists them.
- The button isn't found: `./target/release/lmu-chat --buttons` lists input devices.
  If your wheel isn't readable, add yourself to the `input` group
  (`sudo usermod -aG input $USER`) and log out and in.

## New since the Python version

- Speech recognition built in; no Python packages, no model-loading lag on the
  first reply
- Clear setup in the window: pick the button, get the model, test the mic
- A progress bar for the model download
- Works with PitChief as well as CrewChief
- Typed messages from the window too

## License

[Apache License 2.0](LICENSE): free to use, change and share, including commercially.
If you share LMU Chat or something based on it, keep the license and the
[NOTICE](NOTICE) file, which credits Dj vrYT, and say which files you changed.
The SN Pro font is under the SIL Open Font License (`assets/OFL.txt`).
