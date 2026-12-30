// The JavaScript of agents (code mode), run by QuickJS (vendor/quickjs) without its std and os
// modules: no file, network, environment or timer, only what `sandbox.blood` gives it and a
// `console`. An operation the code calls is queued and answered from Blood between two steps, in
// the order of the calls: C never calls Blood.
#include "vendor/quickjs/quickjs.h"

#include <stdlib.h>
#include <string.h>
#include <time.h>

typedef struct { char *at; size_t len, room; } Text;

// An operation called: its name, its arguments as JSON, how to settle its promise, and an error
// made at the call, whose stack names the line of the agent's code.
typedef struct { Text name, args; JSValue settle[2], error; } Call;

// A promise rejected with no handler yet, and why.
typedef struct { JSValue promise; Text why; } Unhandled;

typedef struct {
    JSRuntime *rt;
    JSContext *ctx;
    // JavaScript time left, and when it ends while code runs (ns).
    int64_t left, end;
    bool late;
    size_t max_console;
    uint32_t calls, max_calls;
    Text console, result;
    Call *queue;
    size_t queued, answered;
    // Bytes of the arguments of the calls not answered yet, and how many there can be.
    size_t waiting, memory;
    Unhandled *unhandled;
    size_t rejected;
    // What the code is called with.
    JSValue given[2];
    int gives;
    // Makes the value of an answer (PRELUDE), and what the code returned.
    JSValue answer, value;
    bool settled, failed, done;
} Sandbox;

static const char NOT_A_FUNCTION[] = "`code` must be one async arrow function, e.g. async () => { const r = await botgma.get_tree({}); return r; }";

// Each operation as an async function. An answer with data is its text as a String object carrying
// the data's fields: scripts that read the text (`.match`) and those that read the fields (`.id`)
// both work.
static const char PRELUDE[] =
    "(call, names) => {\n"
    "    const Text = String, assign = Object.assign, Failure = Error;\n"
    "    const answer = (r) => typeof r === 'string' ? r : assign(new Text(r.text), r.data);\n"
    "    const botgma = Object.freeze(Object.fromEntries(names.map((name) => [name, (args) => {\n"
    "        try { return call(name, new Failure(), args); } catch (e) { return Promise.reject(e); }\n"
    "    }])));\n"
    "    return [botgma, answer];\n"
    "}";

static void push(Text *t, const char *s, size_t n) {
    if (t->len + n + 1 > t->room) {
        size_t room = (t->len + n + 1) * 2;
        char *at = realloc(t->at, room);
        if (!at) abort();
        t->at = at;
        t->room = room;
    }
    memcpy(t->at + t->len, s, n);
    t->len += n;
    t->at[t->len] = 0;
}

static void push_str(Text *t, const char *s) { push(t, s, strlen(s)); }

static void clear(Text *t) {
    free(t->at);
    *t = (Text){0};
}

static int64_t now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void begin(Sandbox *s) { s->end = now() + s->left; }

static void pause_clock(Sandbox *s) { s->left = s->end - now(); }

static int interrupt(JSContext *ctx, void *opaque) {
    Sandbox *s = opaque;
    if (now() > s->end) s->late = true;
    return s->late;
}

// Appends a JavaScript string; nothing for one that is no Unicode text (half of a surrogate pair).
static bool push_js(JSContext *ctx, Text *out, JSValueConst v) {
    size_t len;
    const char *s = JS_ToCStringLen(ctx, &len, v);
    if (!s) {
        JS_FreeValue(ctx, JS_GetException(ctx));
        return false;
    }
    bool whole = true;
    for (size_t i = 0; i + 1 < len; i++) whole = whole && !((unsigned char)s[i] == 0xED && (unsigned char)s[i + 1] >= 0xA0);
    if (whole) push(out, s, len);
    JS_FreeCString(ctx, s);
    return true;
}

// Appends field `name` of an error; `other` when it has none.
static void push_field(JSContext *ctx, Text *out, JSValueConst e, const char *name, const char *other, bool texts_only) {
    JSValue v = JS_GetPropertyStr(ctx, e, name);
    if (JS_IsException(v)) JS_FreeValue(ctx, JS_GetException(ctx));
    if (JS_IsException(v) || JS_IsUndefined(v) || JS_IsNull(v) || (texts_only && !JS_IsString(v)) || !push_js(ctx, out, v)) push_str(out, other);
    JS_FreeValue(ctx, v);
}

static void push_error(JSContext *ctx, Text *out, JSValueConst e) {
    push_field(ctx, out, e, "name", "Error", true);
    push_str(out, ": ");
    push_field(ctx, out, e, "message", "", false);
}

// Appends a value as the agent reads it: strings as they are, errors as "Name: message", the rest
// as JSON. `undefined` is "(no return value)" for a result. False: it cannot be JSON (a circular
// or BigInt value), and why is appended.
static bool describe(JSContext *ctx, Text *out, JSValueConst v, bool result) {
    if (JS_IsString(v)) return push_js(ctx, out, v), true;
    if (JS_IsUndefined(v)) return push_str(out, result ? "(no return value)" : "undefined"), true;
    if (JS_IsError(v)) return push_error(ctx, out, v), true;
    JSValue json = JS_JSONStringify(ctx, v, JS_UNDEFINED, JS_UNDEFINED);
    if (JS_IsException(json)) {
        JSValue e = JS_GetException(ctx);
        if (JS_IsError(e)) push_error(ctx, out, e);
        else push_str(out, "JSON.stringify failed");
        JS_FreeValue(ctx, e);
        return false;
    }
    if (JS_IsUndefined(json)) {
        // A function or a symbol: its text.
        if (!push_js(ctx, out, v)) push_str(out, JS_IsSymbol(v) ? "[symbol]" : "[function]");
        return true;
    }
    // A String object (an answer with data) reads as its text, unquoted.
    JSValue global = JS_GetGlobalObject(ctx), class = JS_GetPropertyStr(ctx, global, "String");
    int is_text = JS_IsObject(v) ? JS_IsInstanceOf(ctx, v, class) : 0;
    if (is_text < 0) JS_FreeValue(ctx, JS_GetException(ctx));
    if (is_text > 0) {
        size_t len;
        const char *s = JS_ToCStringLen(ctx, &len, json);
        JSValue text = s ? JS_ParseJSON(ctx, s, len, "") : JS_EXCEPTION;
        if (JS_IsException(text)) JS_FreeValue(ctx, JS_GetException(ctx));
        if (JS_IsString(text)) {
            JS_FreeValue(ctx, json);
            json = JS_DupValue(ctx, text);
        }
        JS_FreeValue(ctx, text);
        JS_FreeCString(ctx, s);
    }
    push_js(ctx, out, json);
    JS_FreeValue(ctx, class);
    JS_FreeValue(ctx, global);
    JS_FreeValue(ctx, json);
    return true;
}

// A logged or thrown value, saying when it is not JSON.
static void push_shown(JSContext *ctx, Text *out, JSValueConst v) {
    Text one = {0};
    push_str(&one, "");
    if (!describe(ctx, &one, v, false)) {
        push_str(out, "[not JSON: ");
        push_str(&one, "]");
    }
    push(out, one.at, one.len);
    clear(&one);
}

// Appends an uncaught exception with where it happened in the agent's code ("at code.js:3:9").
static void push_thrown(JSContext *ctx, Text *out, JSValueConst v) {
    if (!JS_IsError(v)) {
        push_str(out, "Uncaught ");
        push_shown(ctx, out, v);
        return;
    }
    Text line = {0}, stack = {0};
    push_error(ctx, &line, v);
    // MCP already prefixes errors with "Error: ".
    size_t skip = strncmp(line.at, "Error: ", 7) == 0 ? 7 : 0;
    bool syntax = strncmp(line.at + skip, "SyntaxError", 11) == 0;
    push(out, line.at + skip, line.len - skip);
    push_field(ctx, &stack, v, "stack", "", false);
    for (char *rest = stack.at, *one; (one = strsep(&rest, "\n"));) {
        one += strspn(one, " \t\r");
        if (!strstr(one, "code.js")) continue;
        push_str(out, "\n");
        push_str(out, one);
    }
    if (syntax) {
        push_str(out, "\n");
        push_str(out, NOT_A_FUNCTION);
    }
    clear(&line);
    clear(&stack);
}

static void rejection(JSContext *ctx, JSValueConst promise, JSValueConst reason, bool handled, void *opaque) {
    Sandbox *s = opaque;
    if (!handled) {
        // Reading the reason runs the agent's getters, which can reject other promises: the list
        // is only touched after.
        Unhandled one = {JS_DupValue(ctx, promise), {0}};
        push_thrown(ctx, &one.why, reason);
        // One is reported: the texts of a flood are cut.
        if (s->rejected >= 8 && one.why.len > 4096) {
            Text cut = {0};
            push(&cut, one.why.at, 4096);
            clear(&one.why);
            one.why = cut;
        }
        s->unhandled = realloc(s->unhandled, (s->rejected + 1) * sizeof(Unhandled));
        if (!s->unhandled) abort();
        s->unhandled[s->rejected++] = one;
        return;
    }
    for (size_t i = 0; i < s->rejected; i++) {
        if (!JS_IsStrictEqual(ctx, s->unhandled[i].promise, promise)) continue;
        JS_FreeValue(ctx, s->unhandled[i].promise);
        clear(&s->unhandled[i].why);
        memmove(&s->unhandled[i], &s->unhandled[i + 1], (--s->rejected - i) * sizeof(Unhandled));
        return;
    }
}

// `console.log` and the others: one line per call, none once the console is full. The memory limit
// of the code does not count these texts: a line stops growing past a megabyte.
static JSValue console_line(JSContext *ctx, JSValueConst this, int argc, JSValueConst *argv) {
    Sandbox *s = JS_GetContextOpaque(ctx);
    if (s->console.len > s->max_console) return JS_UNDEFINED;
    Text line = {0};
    for (int i = 0; i < argc && line.len < 1 << 20; i++) {
        if (i) push_str(&line, " ");
        push_shown(ctx, &line, argv[i]);
    }
    push_str(&line, "\n");
    push(&s->console, line.at, line.len);
    clear(&line);
    return JS_UNDEFINED;
}

static JSValue refused(JSContext *ctx, JSValueConst error, const char *why, size_t len) {
    JSValue e = JS_DupValue(ctx, error);
    // Defined, not set: a setter or a frozen prototype of the agent's has no say.
    if (JS_DefinePropertyValueStr(ctx, e, "message", JS_NewStringLen(ctx, why, len), JS_PROP_C_W_E) < 0) JS_FreeValue(ctx, JS_GetException(ctx));
    return e;
}

// call(name, error, args) of PRELUDE: queues the operation, and returns the promise of its answer.
static JSValue call(JSContext *ctx, JSValueConst this, int argc, JSValueConst *argv) {
    Sandbox *s = JS_GetContextOpaque(ctx);
    if (argc < 3) return JS_ThrowTypeError(ctx, "call(name, error, args)");
    if (++s->calls > s->max_calls) {
        Text why = {0};
        char n[16];
        snprintf(n, sizeof n, "%u", s->max_calls);
        push_str(&why, "more than ");
        push_str(&why, n);
        push_str(&why, " operation calls in one execute: split the work into several");
        JSValue e = refused(ctx, argv[1], why.at, why.len);
        clear(&why);
        return JS_Throw(ctx, e);
    }
    Call one = {0};
    push_js(ctx, &one.name, argv[0]);
    if (JS_IsUndefined(argv[2]) || JS_IsNull(argv[2])) push_str(&one.args, "{}");
    else {
        JSValue json = JS_JSONStringify(ctx, argv[2], JS_UNDEFINED, JS_UNDEFINED);
        if (JS_IsException(json)) {
            clear(&one.name);
            return json;
        }
        if (JS_IsString(json)) push_js(ctx, &one.args, json);
        JS_FreeValue(ctx, json);
        if (!one.args.len || one.args.at[0] != '{') {
            JSValue e = JS_ThrowTypeError(ctx, "botgma.%s takes one object argument, e.g. botgma.%s({project: \"demo\"})", one.name.at, one.name.at);
            clear(&one.name);
            clear(&one.args);
            return e;
        }
    }
    // The limit of the runtime does not see these copies.
    bool full = s->waiting + one.args.len > s->memory;
    JSValue promise = full ? JS_ThrowOutOfMemory(ctx) : JS_NewPromiseCapability(ctx, one.settle);
    if (JS_IsException(promise)) {
        clear(&one.name);
        clear(&one.args);
        return promise;
    }
    one.error = JS_DupValue(ctx, argv[1]);
    s->queue = realloc(s->queue, (s->queued + 1) * sizeof(Call));
    if (!s->queue) abort();
    s->queue[s->queued++] = one;
    s->waiting += one.args.len;
    return promise;
}

void botgma_js_free(Sandbox *s) {
    for (size_t i = 0; i < s->queued; i++) {
        clear(&s->queue[i].name);
        clear(&s->queue[i].args);
        JS_FreeValue(s->ctx, s->queue[i].settle[0]);
        JS_FreeValue(s->ctx, s->queue[i].settle[1]);
        JS_FreeValue(s->ctx, s->queue[i].error);
    }
    // Freeing values may settle promises: no more news of them.
    JS_SetHostPromiseRejectionTracker(s->rt, NULL, NULL);
    for (size_t i = 0; i < s->rejected; i++) {
        JS_FreeValue(s->ctx, s->unhandled[i].promise);
        clear(&s->unhandled[i].why);
    }
    for (int i = 0; i < s->gives; i++) JS_FreeValue(s->ctx, s->given[i]);
    JS_FreeValue(s->ctx, s->answer);
    JS_FreeValue(s->ctx, s->value);
    JS_FreeContext(s->ctx);
    JS_FreeRuntime(s->rt);
    clear(&s->console);
    clear(&s->result);
    free(s->queue);
    free(s->unhandled);
    free(s);
}

// A sandbox with `memory` bytes, `ms` of JavaScript time, `max_console` bytes of console and
// `max_calls` operations; NULL when there is no memory for it.
Sandbox *botgma_js_new(uint64_t memory, uint64_t ms, uint64_t max_console, uint32_t max_calls) {
    JSRuntime *rt = JS_NewRuntime();
    if (!rt) return NULL;
    JS_SetMemoryLimit(rt, memory);
    JSContext *ctx = JS_NewContextRaw(rt);
    Sandbox *s = ctx ? calloc(1, sizeof(Sandbox)) : NULL;
    if (!s) {
        if (ctx) JS_FreeContext(ctx);
        JS_FreeRuntime(rt);
        return NULL;
    }
    *s = (Sandbox){.rt = rt, .ctx = ctx, .left = (int64_t)ms * 1000000, .max_console = max_console, .memory = memory, .max_calls = max_calls, .answer = JS_UNDEFINED, .value = JS_UNDEFINED};
    JS_SetContextOpaque(ctx, s);
    // Only the language: no Proxy, typed arrays or timers. Eval compiles the code itself.
    JS_AddIntrinsicBaseObjects(ctx);
    JS_AddIntrinsicEval(ctx);
    JS_AddIntrinsicJSON(ctx);
    JS_AddIntrinsicPromise(ctx);
    JS_AddIntrinsicRegExp(ctx);
    JS_AddIntrinsicRegExpCompiler(ctx);
    JS_AddIntrinsicMapSet(ctx);
    JS_AddIntrinsicDate(ctx);
    JS_SetInterruptHandler(rt, interrupt, s);
    JS_SetHostPromiseRejectionTracker(rt, rejection, s);
    JSValue global = JS_GetGlobalObject(ctx), console = JS_NewObject(ctx);
    static const char *const levels[] = {"log", "info", "warn", "error", "debug"};
    for (int i = 0; i < 5; i++) JS_SetPropertyStr(ctx, console, levels[i], JS_NewCFunction(ctx, console_line, levels[i], 0));
    JS_SetPropertyStr(ctx, global, "console", console);
    JS_FreeValue(ctx, global);
    begin(s);
    return s;
}

static JSValue eval(Sandbox *s, const char *source, size_t len, const char *file) {
    return JS_Eval(s->ctx, source, len, file, JS_EVAL_TYPE_GLOBAL | JS_EVAL_FLAG_STRICT | JS_EVAL_FLAG_BACKTRACE_BARRIER);
}

// Sets global `name`, and gives it to the code's function; takes `v`.
static bool give(Sandbox *s, const char *name, JSValue v) {
    if (JS_IsException(v) || s->gives == 2) return false;
    s->given[s->gives++] = JS_DupValue(s->ctx, v);
    JSValue global = JS_GetGlobalObject(s->ctx);
    int done = JS_SetPropertyStr(s->ctx, global, name, v);
    JS_FreeValue(s->ctx, global);
    return done >= 0;
}

static JSValue parsed(JSContext *ctx, const char *json, size_t len) {
    // The parser wants a 0 after the text.
    Text copy = {0};
    push(&copy, json, len);
    JSValue v = JS_ParseJSON(ctx, copy.at, len, "");
    clear(&copy);
    return v;
}

// Gives the code the value of `json`, under the name `name`.
bool botgma_js_give(Sandbox *s, const char *name, const char *json, size_t len) { return give(s, name, parsed(s->ctx, json, len)); }

// Gives the code `botgma`, with a method for each of the names of the JSON list `names`.
bool botgma_js_operations(Sandbox *s, const char *names, size_t len) {
    JSContext *ctx = s->ctx;
    JSValue make = eval(s, PRELUDE, strlen(PRELUDE), "botgma.js"), list = parsed(ctx, names, len);
    JSValue with[2] = {JS_NewCFunction(ctx, call, "call", 3), list};
    JSValue both = JS_Call(ctx, make, JS_UNDEFINED, 2, (JSValueConst *)with);
    JS_FreeValue(ctx, make);
    JS_FreeValue(ctx, with[0]);
    JS_FreeValue(ctx, list);
    if (JS_IsException(both)) return false;
    s->answer = JS_GetPropertyUint32(ctx, both, 1);
    bool given = give(s, "botgma", JS_GetPropertyUint32(ctx, both, 0));
    JS_FreeValue(ctx, both);
    return given;
}

static void fail(Sandbox *s, const char *why) {
    s->failed = true;
    push_str(&s->result, why);
}

static void fail_thrown(Sandbox *s) {
    JSValue e = JS_GetException(s->ctx);
    s->failed = true;
    push_thrown(s->ctx, &s->result, e);
    JS_FreeValue(s->ctx, e);
}

// Compiles `source`, an expression, and calls the function it is.
void botgma_js_start(Sandbox *s, const char *source, size_t len) {
    begin(s);
    Text copy = {0};
    push(&copy, source, len);
    JSValue f = eval(s, copy.at, len, "code.js");
    clear(&copy);
    if (JS_IsException(f)) fail_thrown(s);
    else if (!JS_IsFunction(s->ctx, f)) fail(s, NOT_A_FUNCTION);
    else {
        s->value = JS_Call(s->ctx, f, JS_UNDEFINED, s->gives, (JSValueConst *)s->given);
        if (JS_IsException(s->value)) fail_thrown(s);
    }
    JS_FreeValue(s->ctx, f);
    pause_clock(s);
}

static bool answer_waits(Sandbox *s) { return s->answered < s->queued; }

// Runs the code until it waits for the answer of an operation (true) or is done (false).
bool botgma_js_step(Sandbox *s) {
    JSContext *ctx = s->ctx;
    begin(s);
    while (!answer_waits(s) && !s->failed && !s->done) {
        if (!s->settled) {
            JSPromiseStateEnum state = JS_IsPromise(s->value) ? JS_PromiseState(ctx, s->value) : JS_PROMISE_FULFILLED;
            if (state == JS_PROMISE_REJECTED) {
                JS_Throw(ctx, JS_PromiseResult(ctx, s->value));
                fail_thrown(s);
                break;
            }
            if (state == JS_PROMISE_FULFILLED) {
                if (JS_IsPromise(s->value)) {
                    JSValue v = JS_PromiseResult(ctx, s->value);
                    JS_FreeValue(ctx, s->value);
                    s->value = v;
                }
                s->settled = true;
                continue;
            }
        }
        JSContext *in;
        int ran = JS_ExecutePendingJob(s->rt, &in);
        if (ran < 0) fail_thrown(s);
        if (ran != 0) continue;
        // What the code started and did not await has run too: its errors count.
        if (!s->settled) fail(s, "the returned promise never settled (nothing left to run)");
        else if (s->late) fail(s, "");
        else if (s->rejected) {
            fail(s, "unhandled promise rejection (await every botgma call, or catch it): ");
            push(&s->result, s->unhandled[0].why.at, s->unhandled[0].why.len);
        } else {
            Text out = {0};
            push_str(&out, "");
            s->done = describe(ctx, &out, s->value, true);
            if (!s->done) {
                fail(s, "the returned value is not JSON (");
                push_str(&out, "): return plain data");
            }
            push(&s->result, out.at, out.len);
            clear(&out);
        }
    }
    pause_clock(s);
    return answer_waits(s);
}

// Answers the operation waited for: `text` is its answer as JSON (a text, or its `text` and
// `data`), or why it failed.
void botgma_js_answer(Sandbox *s, bool ok, const char *text, size_t len) {
    if (!answer_waits(s)) return;
    JSContext *ctx = s->ctx;
    s->waiting -= s->queue[s->answered].args.len;
    clear(&s->queue[s->answered].name);
    clear(&s->queue[s->answered].args);
    // By value: the agent's setters run below and can call operations, which moves the queue.
    Call one = s->queue[s->answered++];
    // The code is over: nothing of it goes on.
    if (s->failed) return;
    begin(s);
    JSValue v = JS_EXCEPTION;
    if (ok) {
        JSValue r = parsed(ctx, text, len);
        if (!JS_IsException(r)) v = JS_Call(ctx, s->answer, JS_UNDEFINED, 1, (JSValueConst *)&r);
        JS_FreeValue(ctx, r);
        ok = !JS_IsException(v);
        if (!ok) v = JS_GetException(ctx);
    } else v = refused(ctx, one.error, text, len);
    JS_FreeValue(ctx, JS_Call(ctx, one.settle[ok ? 0 : 1], JS_UNDEFINED, 1, (JSValueConst *)&v));
    JS_FreeValue(ctx, v);
    pause_clock(s);
}

// Copies a text to `out`, as much as fits, and returns its length: the name of the operation
// waited for (0), its arguments (1), the result (2), the console (3).
uint64_t botgma_js_read(Sandbox *s, uint32_t what, char *out, size_t room) {
    Text none = {0}, *t = what == 2 ? &s->result : what == 3 ? &s->console : !answer_waits(s) ? &none : what == 0 ? &s->queue[s->answered].name : &s->queue[s->answered].args;
    if (t->len) memcpy(out, t->at, t->len < room ? t->len : room);
    return t->len;
}

bool botgma_js_ok(Sandbox *s) { return s->done; }

bool botgma_js_late(Sandbox *s) { return s->late; }
