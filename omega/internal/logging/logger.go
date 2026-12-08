package logging

import (
	"context"
	"fmt"
	"io"
	"log/slog"
	"os"
	"regexp"
	"runtime/debug"
	"sync"
	"time"
)

var (
	secretKeyRe   = regexp.MustCompile(`(?i)(password|secret|api_key|token|authorization|nvapi)`)
	nvapiPrefixRe = regexp.MustCompile(`nvapi-[A-Za-z0-9_.\-]+`)
	dsnRe         = regexp.MustCompile(`(password|secret)=[^ &\n]+`)
)

// Logger wraps slog with structured fields and request ID correlation.
type Logger struct {
	*slog.Logger
	level  slog.Level
	output io.Writer
	mu     sync.Mutex
}

// NewLogger creates a production-ready structured logger.
func NewLogger(level slog.Level, output io.Writer) *Logger {
	return &Logger{
		Logger: slog.New(slog.NewJSONHandler(output, &slog.HandlerOptions{
			Level:       level,
			AddSource:   true,
			ReplaceAttr: replaceAttr,
		})),
		level:  level,
		output: output,
	}
}

// NewDefaultLogger creates a logger writing to stderr with info level.
func NewDefaultLogger() *Logger {
	return NewLogger(slog.LevelInfo, os.Stderr)
}

// replaceAttr customizes log output for production consistency and redacts secrets.
func replaceAttr(groups []string, a slog.Attr) slog.Attr {
	if a.Key == slog.TimeKey {
		a.Value = slog.StringValue(a.Value.Time().Format(time.RFC3339Nano))
	}
	if a.Key == slog.LevelKey {
		a.Value = slog.StringValue(a.Value.String())
	}
	if a.Key == slog.SourceKey {
		if source, ok := a.Value.Any().(*slog.Source); ok {
			source.File = shortenPath(source.File)
		}
	}
	// Redact any attribute whose key looks like a secret.
	if secretKeyRe.MatchString(a.Key) {
		a.Value = slog.StringValue("***REDACTED***")
	}
	// Redact nvapi- keys and password=... values appearing anywhere in string values.
	if s, ok := a.Value.Any().(string); ok {
		if nvapiPrefixRe.MatchString(s) || dsnRe.MatchString(s) {
			a.Value = slog.StringValue(maskSecrets(s))
		}
	}
	return a
}

// maskSecrets replaces nvapi- tokens and password=... substrings inside a string value.
func maskSecrets(s string) string {
	s = nvapiPrefixRe.ReplaceAllString(s, "nvapi-***REDACTED***")
	s = dsnRe.ReplaceAllString(s, "$1=***REDACTED***")
	return s
}

func shortenPath(path string) string {
	lastSlash := -1
	secondLastSlash := -1
	for i := len(path) - 1; i >= 0; i-- {
		if path[i] == '/' {
			if lastSlash == -1 {
				lastSlash = i
			} else {
				secondLastSlash = i
				break
			}
		}
	}
	if secondLastSlash >= 0 {
		return path[secondLastSlash+1:]
	}
	if lastSlash >= 0 {
		return path[lastSlash+1:]
	}
	return path
}

// WithRequestID adds a request ID to the logger context.
func (l *Logger) WithRequestID(requestID string) *Logger {
	return &Logger{
		Logger: l.Logger.With("request_id", requestID),
		level:  l.level,
		output: l.output,
	}
}

// WithComponent adds a component name to the logger context.
func (l *Logger) WithComponent(component string) *Logger {
	return &Logger{
		Logger: l.Logger.With("component", component),
		level:  l.level,
		output: l.output,
	}
}

// WithFields adds arbitrary structured fields to the logger context.
func (l *Logger) WithFields(fields map[string]interface{}) *Logger {
	attrs := make([]any, 0, len(fields)*2)
	for k, v := range fields {
		attrs = append(attrs, k, v)
	}
	return &Logger{
		Logger: l.Logger.With(attrs...),
		level:  l.level,
		output: l.output,
	}
}

// RecoverWithStack recovers from a panic and logs the stack trace.
func (l *Logger) RecoverWithStack(component string) {
	if r := recover(); r != nil {
		l.Error("panic recovered",
			"component", component,
			"panic", fmt.Sprintf("%v", r),
			"stack", string(debug.Stack()),
		)
		panic(r)
	}
}

type contextKey string

const loggerKey contextKey = "logger"

// FromContext extracts the logger from a context, or returns a default.
func FromContext(ctx context.Context) *Logger {
	if l, ok := ctx.Value(loggerKey).(*Logger); ok {
		return l
	}
	return NewDefaultLogger()
}

// ToContext stores the logger in a context.
func ToContext(ctx context.Context, l *Logger) context.Context {
	return context.WithValue(ctx, loggerKey, l)
}

// GenerateRequestID creates a unique request ID.
func GenerateRequestID() string {
	return fmt.Sprintf("req_%d", time.Now().UnixNano())
}
