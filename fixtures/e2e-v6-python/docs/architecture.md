# Architecture

The command line (`cli`) uses the library (`lib`) only through its published operation `decide`.
It never reaches an internal module of the library.
