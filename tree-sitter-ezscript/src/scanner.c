/**
 * @file External scanner for EzScript.
 *
 * EzScript is indentation-based, so NEWLINE / INDENT / DEDENT tokens can not
 * be produced by a context-free lexer alone: they need a stack of open
 * indentation levels, following the classic approach of tree-sitter-python.
 *
 * The scanner also tracks open string delimiters. It owns STRING_START /
 * STRING_CONTENT / STRING_END so that string contents keep their own color
 * even when they contain `#` (an internal comment token would otherwise win
 * by matching to the end of the line), and so that `{...}` interpolation
 * placeholders are returned to the grammar as real expression nodes.
 *
 * Comments are a normal grammar token (`comment: token(seq('#', ...))`) and
 * are never consumed here: whenever this scanner sees `#`, it returns false
 * so the parser gets a real comment node — also for comment-only lines
 * between a block header and its body.
 */

#include "tree_sitter/parser.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

enum TokenType {
    NEWLINE,
    INDENT,
    DEDENT,
    STRING_START,
    STRING_CONTENT,
    STRING_END,
    INTERP_OPEN,
};

// EzScript counts a tab as the next multiple of this many columns.
#define TAB_WIDTH 4

typedef struct {
    uint16_t indents[TREE_SITTER_SERIALIZATION_BUFFER_SIZE / 2];
    size_t indent_count;
    // The opening quote of each open string literal, 0 when none is open.
    uint8_t delimiters[255];
    size_t delimiter_count;
} Scanner;

static void advance(TSLexer *lexer) { lexer->advance(lexer, false); }

static void skip(TSLexer *lexer) { lexer->advance(lexer, true); }

bool tree_sitter_ezscript_external_scanner_scan(
    void *payload, TSLexer *lexer, const bool *valid_symbols) {
    Scanner *scanner = (Scanner *)payload;

    // --------------------------------------------------------------
    // String contents. Runs first because external tokens win over the
    // internal lexer: a `#` inside a string stays string content even
    // though a comment token would match longer.
    // --------------------------------------------------------------
    if (valid_symbols[STRING_CONTENT] && scanner->delimiter_count > 0) {
        uint8_t end_char = scanner->delimiters[scanner->delimiter_count - 1];
        bool has_content = false;
        while (lexer->lookahead) {
            if (lexer->lookahead == '\\') {
                // Stop before the escape so the grammar lexes it.
                lexer->mark_end(lexer);
                lexer->result_symbol = STRING_CONTENT;
                return has_content;
            }
            if (lexer->lookahead == end_char) {
                if (has_content) {
                    lexer->mark_end(lexer);
                    lexer->result_symbol = STRING_CONTENT;
                    return true;
                }
                // The closing quote.
                advance(lexer);
                lexer->mark_end(lexer);
                scanner->delimiter_count--;
                lexer->result_symbol = STRING_END;
                return true;
            }
            if (lexer->lookahead == '{') {
                // Interpolation placeholder only when a matching '}'
                // follows before the string ends; otherwise the '{' is a
                // literal character, like in the interpreter. The token
                // covers just the '{' (mark_end below); the peeked bytes
                // are re-lexed after the token is returned.
                advance(lexer);
                lexer->mark_end(lexer);
                bool closing = false;
                while (lexer->lookahead && lexer->lookahead != '\n' &&
                       lexer->lookahead != end_char) {
                    if (lexer->lookahead == '}') {
                        closing = true;
                        break;
                    }
                    advance(lexer);
                }
                if (closing && valid_symbols[INTERP_OPEN]) {
                    lexer->result_symbol = INTERP_OPEN;
                    return true;
                }
                has_content = true; // literal '{' (and the peeked bytes)
                continue;
            }
            if (lexer->lookahead == '}') {
                // A stray '}' is a literal character: the '}' that closes
                // an interpolation is consumed by the grammar from inside
                // the interpolation, where this branch is not called.
                advance(lexer);
                has_content = true;
                continue;
            }
            if (lexer->lookahead == '\n') {
                // Unterminated string: let error recovery handle it.
                return false;
            }
            advance(lexer);
            has_content = true;
        }
        return false; // EOF inside a string
    }

    // --------------------------------------------------------------
    // Newline / indentation, then a possible string start.
    // The whitespace loop below ALWAYS runs: even in parser states that
    // allow no newline token (inside a bracketed expression such as a
    // multi-line list or dictionary), it must skip forward so the
    // string-start check at the end can reach a quote on a later line.
    //
    // The tokens produced here (NEWLINE / INDENT / DEDENT) are
    // zero-length: mark_end stays at the entry position. The bytes the
    // loop skips are re-examined on the next lex call, in a parser state
    // that may now allow, say, a DEDENT it previously could not (this is
    // how tree-sitter-python does it).
    // --------------------------------------------------------------
    bool found_end_of_line = false;
    uint16_t indent_length = 0;

    lexer->mark_end(lexer);
    for (;;) {
        if (lexer->lookahead == '\n') {
            found_end_of_line = true;
            indent_length = 0;
            skip(lexer);
        } else if (lexer->lookahead == ' ') {
            indent_length++;
            skip(lexer);
        } else if (lexer->lookahead == '\r' || lexer->lookahead == '\f') {
            indent_length = 0;
            skip(lexer);
        } else if (lexer->lookahead == '\t') {
            indent_length = (uint16_t)((indent_length / TAB_WIDTH + 1) * TAB_WIDTH);
            skip(lexer);
        } else if (lexer->lookahead == '#') {
            // Never eat comments: returning false lets the parser produce
            // a real comment node instead.
            return false;
        } else if (lexer->eof(lexer)) {
            indent_length = 0;
            found_end_of_line = true;
            break;
        } else {
            break;
        }
    }

    if (found_end_of_line) {
        uint16_t current = scanner->indents[scanner->indent_count - 1];

        if (valid_symbols[INDENT] && indent_length > current) {
            if (scanner->indent_count <
                sizeof(scanner->indents) / sizeof(scanner->indents[0])) {
                scanner->indents[scanner->indent_count++] = indent_length;
            }
            lexer->result_symbol = INDENT;
            return true;
        }

        // One dedent per call; a multi-level dedent re-invokes the scanner
        // until every closed level is popped. Even when the next line
        // dedents, a statement still needs its newline first: the DEDENT
        // is requested by the following call.
        if (indent_length < current && valid_symbols[DEDENT]) {
            scanner->indent_count--;
            lexer->result_symbol = DEDENT;
            return true;
        }

        if (valid_symbols[NEWLINE]) {
            lexer->result_symbol = NEWLINE;
            return true;
        }
    }

    // --------------------------------------------------------------
    // A string literal starts here.
    // --------------------------------------------------------------
    if (valid_symbols[STRING_START] &&
        (lexer->lookahead == '"' || lexer->lookahead == '\'')) {
        uint8_t quote = (uint8_t)lexer->lookahead;
        advance(lexer);
        lexer->mark_end(lexer);
        if (scanner->delimiter_count < sizeof(scanner->delimiters)) {
            scanner->delimiters[scanner->delimiter_count++] = quote;
        }
        lexer->result_symbol = STRING_START;
        return true;
    }

    return false;
}

unsigned tree_sitter_ezscript_external_scanner_serialize(
    void *payload, char *buffer) {
    Scanner *scanner = (Scanner *)payload;
    size_t size = 0;

    buffer[size++] = (char)scanner->delimiter_count;
    size_t count = scanner->delimiter_count;
    if (count > 0) {
        for (size_t i = 0; i < count; i++) {
            buffer[size++] = (char)scanner->delimiters[i];
        }
    }

    // The first indent (0) is implicit.
    for (size_t i = 1; i < scanner->indent_count; i++) {
        if (size + 2 > TREE_SITTER_SERIALIZATION_BUFFER_SIZE) {
            break;
        }
        uint16_t value = scanner->indents[i];
        buffer[size++] = (char)(value & 0xFF);
        buffer[size++] = (char)((value >> 8) & 0xFF);
    }

    return (unsigned)size;
}

void tree_sitter_ezscript_external_scanner_deserialize(
    void *payload, const char *buffer, unsigned length) {
    Scanner *scanner = (Scanner *)payload;

    scanner->delimiter_count = 0;
    scanner->indent_count = 1;
    scanner->indents[0] = 0;

    if (length == 0) {
        return;
    }

    size_t size = 0;
    size_t count = (uint8_t)buffer[size++];
    if (count > sizeof(scanner->delimiters)) {
        count = sizeof(scanner->delimiters);
    }
    for (size_t i = 0; i < count; i++) {
        scanner->delimiters[i] = (uint8_t)buffer[size++];
    }
    scanner->delimiter_count = count;

    while (size + 1 < length &&
           scanner->indent_count < sizeof(scanner->indents) / sizeof(scanner->indents[0])) {
        uint16_t value = (unsigned char)buffer[size] |
                         ((unsigned char)buffer[size + 1] << 8);
        scanner->indents[scanner->indent_count++] = value;
        size += 2;
    }
}

void *tree_sitter_ezscript_external_scanner_create() {
    Scanner *scanner = (Scanner *)calloc(1, sizeof(Scanner));
    scanner->indent_count = 1;
    scanner->indents[0] = 0;
    return scanner;
}

void tree_sitter_ezscript_external_scanner_destroy(void *payload) {
    free(payload);
}
