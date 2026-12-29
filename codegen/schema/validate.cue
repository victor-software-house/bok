@extern(embed)

package schema

import "github.com/victor-software-house/bok/schemas"

config: schemas.#ConfigSchemaStrict
config: _ @embed(file="config.toml")

defaults: schemas.#DefaultsSchemaStrict
defaults: _ @embed(file="defaults.toml")

grammar: schemas.#GrammarSchemaStrict
grammar: _ @embed(file="grammar.toml")
