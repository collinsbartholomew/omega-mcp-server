package bridge

// sanitize.go normalizes what the bridge forwards: a conversation's tool-call
// arguments must be a JSON object string, which is the only shape the
// providers accept. A client may send them as an object (the Anthropic wire
// does), as null, or as an empty string - and a client that replays a stored
// session replays whatever that session recorded, which is how a single bad
// row (a tool call whose arguments were a bare string literal) made every
// later request in a session fail with the provider's 400 "must be a valid
// JSON object string".
//
// The edit is byte-preserving: everything the caller wrote is kept as-is and
// only the arguments values change, so key order, unknown fields and
// large-integer precision survive the way the client sent them.

import (
	"bytes"
	"encoding/json"
	"errors"
	"strconv"
)

// sanitizeToolCallArguments rewrites a conversation's tool-call arguments so
// every one of them is a JSON object string. A body that parses to nothing
// tool-call-shaped is returned untouched.
func sanitizeToolCallArguments(body []byte) []byte {
	doc, ok := parseOrdered(body)
	if !ok {
		return body
	}
	if !sanitizeOrderedToolCalls(doc) {
		return body
	}
	out, err := json.Marshal(doc)
	if err != nil {
		return body
	}
	return out
}

// ordered is a JSON value whose object preserves the field order it was parsed
// with; a leaf is kept as raw bytes so an untouched value is re-encoded
// exactly as it arrived.
type ordered struct {
	raw     json.RawMessage
	fields  []orderedField
	isArray bool
}

type orderedField struct {
	key   string
	value ordered
}

func (o ordered) field(name string) (ordered, bool) {
	for _, field := range o.fields {
		if field.key == name {
			return field.value, true
		}
	}
	return ordered{}, false
}

// parseOrdered parses one JSON document into the order-preserving shape.
func parseOrdered(body []byte) (ordered, bool) {
	decoder := json.NewDecoder(bytes.NewReader(body))
	decoder.UseNumber()
	value, err := readOrdered(decoder)
	if err != nil {
		return ordered{}, false
	}
	return value, true
}

func readOrdered(decoder *json.Decoder) (ordered, error) {
	token, err := decoder.Token()
	if err != nil {
		return ordered{}, err
	}
	switch value := token.(type) {
	case json.Delim:
		if value == '{' {
			var fields []orderedField
			for decoder.More() {
				name, err := decoder.Token()
				if err != nil {
					return ordered{}, err
				}
				key, ok := name.(string)
				if !ok {
					return ordered{}, errors.New("object key is not a string")
				}
				child, err := readOrdered(decoder)
				if err != nil {
					return ordered{}, err
				}
				fields = append(fields, orderedField{key: key, value: child})
			}
			if _, err := decoder.Token(); err != nil {
				return ordered{}, err
			}
			return ordered{fields: fields}, nil
		}
		var items []orderedField
		for decoder.More() {
			child, err := readOrdered(decoder)
			if err != nil {
				return ordered{}, err
			}
			items = append(items, orderedField{value: child})
		}
		if _, err := decoder.Token(); err != nil {
			return ordered{}, err
		}
		return ordered{fields: items, isArray: true}, nil
	case string:
		// The decoder hands back the token's value, not its raw JSON text, so
		// a string's raw must carry its quotes or the marshal emits bare.
		encoded, err := json.Marshal(value)
		if err != nil {
			return ordered{}, err
		}
		return ordered{raw: encoded}, nil
	case json.Number:
		return ordered{raw: json.RawMessage(value.String())}, nil
	case bool:
		return ordered{raw: json.RawMessage(strconv.FormatBool(value))}, nil
	case nil:
		return ordered{raw: json.RawMessage("null")}, nil
	}
	return ordered{}, errors.New("unsupported token")
}

// sanitizeOrderedToolCalls walks messages[*].tool_calls[*].function.arguments
// and rewrites each into a JSON object string. The walk mutates through index
// chains because a slice element's fields share the document's backing array:
// an assignment at any depth lands in the document the caller sent.
func sanitizeOrderedToolCalls(root ordered) bool {
	messages, ok := root.field("messages")
	if !ok {
		return false
	}
	changed := false
	for _, message := range messages.fields {
		calls, ok := message.value.field("tool_calls")
		if !ok {
			continue
		}
		for _, call := range calls.fields {
			for callIndex := range call.value.fields {
				if call.value.fields[callIndex].key != "function" {
					continue
				}
				function := &call.value.fields[callIndex].value
				for index := range function.fields {
					if function.fields[index].key != "arguments" {
						continue
					}
					if value, ok := normalizeArguments(function.fields[index].value); ok {
						function.fields[index].value = value
						changed = true
					}
				}
			}
		}
	}
	return changed
}

// normalizeArguments returns the arguments value as a JSON object string, and
// reports whether it changed. A string that already carries an object is left
// alone; a parsed object is re-quoted (its inner bytes preserved); null, empty
// and non-object values become "{}".
func normalizeArguments(value ordered) (ordered, bool) {
	var current []byte
	switch {
	case value.isArray:
		// An array is never a valid arguments payload.
	case len(value.fields) > 0:
		inner, err := json.Marshal(value)
		if err != nil {
			return value, false
		}
		current = inner
	default:
		current = value.raw
	}
	trimmed := bytes.TrimSpace(current)
	objectString := json.RawMessage(strconv.Quote("{}"))
	if len(trimmed) == 0 || bytes.Equal(trimmed, []byte("null")) {
		return ordered{raw: objectString}, true
	}
	if trimmed[0] == '"' {
		var text string
		if err := json.Unmarshal(trimmed, &text); err != nil {
			return ordered{raw: objectString}, true
		}
		inner := bytes.TrimSpace([]byte(text))
		if len(inner) == 0 || bytes.Equal(inner, []byte("null")) || inner[0] != '{' {
			return ordered{raw: objectString}, true
		}
		return value, false
	}
	if trimmed[0] == '{' {
		return ordered{raw: json.RawMessage(strconv.Quote(string(trimmed)))}, true
	}
	return ordered{raw: objectString}, true
}

// MarshalJSON re-encodes the order-preserving document: an object's fields in
// their parsed order, a leaf's raw bytes untouched, and an array as an array.
func (o ordered) MarshalJSON() ([]byte, error) {
	if o.isArray {
		var out bytes.Buffer
		out.WriteByte('[')
		for index, field := range o.fields {
			if index > 0 {
				out.WriteByte(',')
			}
			child, err := field.value.MarshalJSON()
			if err != nil {
				return nil, err
			}
			out.Write(child)
		}
		out.WriteByte(']')
		return out.Bytes(), nil
	}
	if o.fields == nil {
		if len(o.raw) > 0 {
			return o.raw, nil
		}
		return []byte("null"), nil
	}
	var out bytes.Buffer
	out.WriteByte('{')
	for index, field := range o.fields {
		if index > 0 {
			out.WriteByte(',')
		}
		name, err := json.Marshal(field.key)
		if err != nil {
			return nil, err
		}
		out.Write(name)
		out.WriteByte(':')
		child, err := field.value.MarshalJSON()
		if err != nil {
			return nil, err
		}
		out.Write(child)
	}
	out.WriteByte('}')
	return out.Bytes(), nil
}
