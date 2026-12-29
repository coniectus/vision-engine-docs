// Reads a script into one JSON tree: errors, comments, statements and expressions with their places.
// It never runs the script.
#include "Luau/Parser.h"
#include "Luau/Ast.h"
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <unordered_map>
using namespace Luau;

struct J {
    std::string o;
    std::unordered_map<const AstLocal*, int> ids;
    int depth = 0;
    void str(const char* s, size_t n) {
        o += '"';
        for (size_t i = 0; i < n; i++) {
            unsigned char c = (unsigned char)s[i];
            if (c == '"' || c == '\\') { o += '\\'; o += (char)c; }
            else if (c < 0x20) { char b[8]; snprintf(b, sizeof b, "\\u%04x", c); o += b; }
            else o += (char)c;
        }
        o += '"';
    }
    void str(const std::string& s) { str(s.data(), s.size()); }
    void key(const char* k) { o += ",\""; o += k; o += "\":"; }
    void loc(const Location& l) {
        o += "\"l\":[" + std::to_string(l.begin.line) + "," + std::to_string(l.begin.column) + "," +
             std::to_string(l.end.line) + "," + std::to_string(l.end.column) + "]";
    }
    int lid(const AstLocal* a) {
        auto it = ids.find(a); if (it != ids.end()) return it->second;
        int n = (int)ids.size(); ids[a] = n; return n;
    }
    void local(const AstLocal* a) {
        o += "{\"k\":\"Var\",";
        loc(a->location);
        key("name"); str(a->name.value ? a->name.value : "");
        key("id"); o += std::to_string(lid(a));
        if (a->annotation) { key("ann"); o += '{'; loc(a->annotation->location); o += '}'; }
        o += '}';
    }
    void type(AstType* t) {
        if (!t) { o += "null"; return; }
        o += '{'; loc(t->location); o += '}';
    }
    void exprs(const AstArray<AstExpr*>& a) { o += '['; for (size_t i = 0; i < a.size; i++) { if (i) o += ','; expr(a.data[i]); } o += ']'; }
    void locals(const AstArray<AstLocal*>& a) { o += '['; for (size_t i = 0; i < a.size; i++) { if (i) o += ','; local(a.data[i]); } o += ']'; }
    void stats(const AstArray<AstStat*>& a) { o += '['; for (size_t i = 0; i < a.size; i++) { if (i) o += ','; stat(a.data[i]); } o += ']'; }
    void func(AstExprFunction* f) {
        o += "{\"k\":\"Function\","; loc(f->location);
                key("args"); locals(f->args);
                        key("body"); stats(f->body->body);
        o += '}';
    }
    void expr(AstExpr* e) {
        if (!e) { o += "null"; return; }
        if (++depth > 400) { o += "null"; depth--; return; }
        o += '{';
        if (auto n = e->as<AstExprGroup>()) { o += "\"k\":\"Group\","; loc(n->location); key("e"); expr(n->expr); }
        else if (e->is<AstExprConstantNil>()) { o += "\"k\":\"Nil\","; loc(e->location); }
        else if (auto n = e->as<AstExprConstantBool>()) { o += "\"k\":\"Bool\","; loc(n->location); key("yes"); o += n->value ? "true" : "false"; }
        else if (auto n = e->as<AstExprConstantNumber>()) { o += "\"k\":\"Number\","; loc(n->location); }
        else if (auto n = e->as<AstExprConstantString>()) { o += "\"k\":\"String\","; loc(n->location); key("v"); str(n->value.data, n->value.size); }
        else if (auto n = e->as<AstExprLocal>()) { o += "\"k\":\"Local\","; loc(n->location); key("name"); str(n->local->name.value); key("id"); o += std::to_string(lid(n->local)); }
        else if (auto n = e->as<AstExprGlobal>()) { o += "\"k\":\"Global\","; loc(n->location); key("name"); str(n->name.value); }
        else if (e->is<AstExprVarargs>()) { o += "\"k\":\"Varargs\","; loc(e->location); }
        else if (auto n = e->as<AstExprCall>()) { o += "\"k\":\"Call\","; loc(n->location); key("f"); expr(n->func); key("args"); exprs(n->args); }
        else if (auto n = e->as<AstExprIndexName>()) { o += "\"k\":\"IndexName\","; loc(n->location); key("op"); o += n->op == ':' ? "\":\"" : "\".\""; key("name"); str(n->index.value); key("il"); o += '['; o += std::to_string(n->indexLocation.begin.line) + "," + std::to_string(n->indexLocation.begin.column) + "," + std::to_string(n->indexLocation.end.line) + "," + std::to_string(n->indexLocation.end.column) + "]"; key("e"); expr(n->expr); }
        else if (auto n = e->as<AstExprIndexExpr>()) { o += "\"k\":\"Index\","; loc(n->location); key("e"); expr(n->expr); key("i"); expr(n->index); }
        else if (auto n = e->as<AstExprFunction>()) { o.pop_back(); func(n); depth--; return; }
        else if (auto n = e->as<AstExprTable>()) {
            o += "\"k\":\"Table\","; loc(n->location); key("items"); o += '[';
            for (size_t i = 0; i < n->items.size; i++) { if (i) o += ','; auto& it = n->items.data[i];
                o += "{\"kind\":"; o += it.kind == AstExprTable::Item::Kind::List ? "\"list\"" : it.kind == AstExprTable::Item::Kind::Record ? "\"record\"" : "\"general\"";
                key("key"); expr(it.key); key("value"); expr(it.value); o += '}'; }
            o += ']';
        }
        else if (auto n = e->as<AstExprUnary>()) { o += "\"k\":\"Unary\","; loc(n->location); key("op"); str(toString(n->op)); key("e"); expr(n->expr); }
        else if (auto n = e->as<AstExprBinary>()) { o += "\"k\":\"Binary\","; loc(n->location); key("op"); str(toString(n->op)); key("a"); expr(n->left); key("b"); expr(n->right); }
        else if (auto n = e->as<AstExprTypeAssertion>()) { o += "\"k\":\"Cast\","; loc(n->location); key("e"); expr(n->expr); key("t"); type(n->annotation); }
        else if (auto n = e->as<AstExprIfElse>()) { o += "\"k\":\"IfElse\","; loc(n->location); key("c"); expr(n->condition); key("a"); expr(n->trueExpr); key("b"); expr(n->falseExpr); }
        else if (auto n = e->as<AstExprInterpString>()) { o += "\"k\":\"Interp\","; loc(n->location); key("parts"); exprs(n->expressions); }
        else if (auto n = e->as<AstExprInstantiate>()) { o += "\"k\":\"Group\","; loc(n->location); key("e"); expr(n->expr); }
        else if (auto n = e->as<AstExprError>()) { o += "\"k\":\"ErrorExpr\","; loc(n->location); key("parts"); exprs(n->expressions); }
        else { o += "\"k\":\"Other\","; loc(e->location); }
        o += '}';
        depth--;
    }
    void stat(AstStat* s) {
        if (!s) { o += "null"; return; }
        if (++depth > 400) { o += "null"; depth--; return; }
        o += '{';
        if (auto n = s->as<AstStatBlock>()) { o += "\"k\":\"Block\","; loc(n->location); key("body"); stats(n->body); }
        else if (auto n = s->as<AstStatIf>()) { o += "\"k\":\"If\","; loc(n->location); key("c"); expr(n->condition); key("then"); stat(n->thenbody); key("else"); stat(n->elsebody); }
        else if (auto n = s->as<AstStatWhile>()) { o += "\"k\":\"While\","; loc(n->location); key("c"); expr(n->condition); key("body"); stats(n->body->body); }
        else if (auto n = s->as<AstStatRepeat>()) { o += "\"k\":\"Repeat\","; loc(n->location); key("c"); expr(n->condition); key("body"); stats(n->body->body); }
        else if (s->is<AstStatBreak>()) { o += "\"k\":\"Break\","; loc(s->location); }
        else if (s->is<AstStatContinue>()) { o += "\"k\":\"Continue\","; loc(s->location); }
        else if (auto n = s->as<AstStatReturn>()) { o += "\"k\":\"Return\","; loc(n->location); key("list"); exprs(n->list); }
        else if (auto n = s->as<AstStatExpr>()) { o += "\"k\":\"Expr\","; loc(n->location); key("e"); expr(n->expr); }
        else if (auto n = s->as<AstStatLocal>()) { o += "\"k\":\"Declare\","; loc(n->location); key("vars"); locals(n->vars); key("values"); exprs(n->values); }
        else if (auto n = s->as<AstStatFor>()) { o += "\"k\":\"For\","; loc(n->location); key("var"); local(n->var); key("from"); expr(n->from); key("to"); expr(n->to); key("step"); expr(n->step); key("body"); stats(n->body->body); }
        else if (auto n = s->as<AstStatForIn>()) { o += "\"k\":\"ForIn\","; loc(n->location); key("vars"); locals(n->vars); key("values"); exprs(n->values); key("body"); stats(n->body->body); }
        else if (auto n = s->as<AstStatAssign>()) { o += "\"k\":\"Assign\","; loc(n->location); key("vars"); exprs(n->vars); key("values"); exprs(n->values); }
        else if (auto n = s->as<AstStatCompoundAssign>()) { o += "\"k\":\"Compound\","; loc(n->location); key("op"); str(toString(n->op)); key("var"); expr(n->var); key("value"); expr(n->value); }
        else if (auto n = s->as<AstStatFunction>()) { o += "\"k\":\"Func\","; loc(n->location); key("target"); expr(n->name); key("func"); func(n->func); }
        else if (auto n = s->as<AstStatLocalFunction>()) { o += "\"k\":\"LocalFunc\","; loc(n->location); key("target"); local(n->name); key("func"); func(n->func); }
        else if (auto n = s->as<AstStatTypeAlias>()) { o += "\"k\":\"TypeAlias\","; loc(n->location); key("name"); str(n->name.value); key("t"); type(n->type); }
        else if (auto n = s->as<AstStatError>()) { o += "\"k\":\"ErrorStat\","; loc(n->location); key("parts"); exprs(n->expressions); key("stats"); stats(n->statements); }
        else { o += "\"k\":\"OtherStat\","; loc(s->location); }
        o += '}';
        depth--;
    }
};

extern "C" char* luau_read(const char* s, size_t n) {
    std::string out;
    try {
        Allocator a; AstNameTable names(a); ParseOptions o; o.captureComments = true;
        ParseResult r = Parser::parse(s, n, names, a, o);
        J j;
        j.o = "{\"errors\":[";
        for (size_t i = 0; i < r.errors.size(); i++) { if (i) j.o += ','; j.o += '{'; j.loc(r.errors[i].getLocation()); j.key("msg"); j.str(r.errors[i].getMessage()); j.o += '}'; }
        j.o += "],\"comments\":[";
        for (size_t i = 0; i < r.commentLocations.size(); i++) { if (i) j.o += ','; j.o += '{'; j.loc(r.commentLocations[i].location); j.key("broken"); j.o += r.commentLocations[i].type == Lexeme::BrokenComment ? "true" : "false"; j.o += '}'; }
        j.o += "],\"root\":";
        j.stat(r.root);
        j.o += "}";
        out = std::move(j.o);
    } catch (const std::exception&) { out.clear(); }
    char* p = (char*)malloc(out.size() + 1); if (p) memcpy(p, out.c_str(), out.size() + 1); return p;
}
extern "C" void luau_free(char* p) { free(p); }
