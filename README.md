# grost

grost turns Rust values into bytes and back.

- **You describe a message once.** grost generates its Rust types: owned, borrowed from the input, or read on demand, each of them whole or with only the fields that you ask for.
- **groto is its binary format.** Another format, such as JSON, can carry the same messages.
- **A program in the middle can change one field and pass the message on.** The fields that it does not know go with it.

This branch is a new start, beside the first version on `main`. The format is a draft. Its bytes can still change, so do not store them yet. Nothing is published.
