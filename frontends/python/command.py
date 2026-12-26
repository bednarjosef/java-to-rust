"""The command line: `sys.argv`, and programs that read it with `argparse`.

What `add_argument` and its kin say of the arguments is known before the program runs, and Core takes it as a
table. The parser itself is nothing that the port has.
"""
import ast

from scopes import Refused
from shapes import BOOL, FLOAT, INT, NONE, T

ARGV = "sys.argv"
PARSER = "argparse.ArgumentParser"
KINDS = {"int": INT, "float": FLOAT, "str": None}
# What only the text for `--help` says.
SHOWN = {"help", "metavar"}


class Commands:
    # ---- the list of what the program was called with

    def argv_part(self, node):
        """`sys.argv` or a part of it that is not one element, as a stream."""
        t = T("stream", [self.argument_type()])
        s = self.op(t, "sys.args")
        if isinstance(node, ast.Subscript):
            first = node.slice.lower
            if node.slice.upper or node.slice.step or not (isinstance(first, ast.Constant) and isinstance(first.value, int)):
                return None
            s = self.op(t, "stream.skip", s, self.int(first.value)) if first.value else s
        return s

    def is_argv(self, node):
        """Whether it is the list itself or `sys.argv[n:]`."""
        if isinstance(node, ast.Subscript) and isinstance(node.slice, ast.Slice):
            node = node.value
        return isinstance(node, (ast.Attribute, ast.Name)) and self.d.library(node) == ARGV

    def argv_list(self, node):
        s = self.argv_part(node)
        return s and self.collect(s, "into.list", T("list", [self.item(s)]), node)

    @staticmethod
    def argument_type():
        t = T("str")
        t.long = True
        return t

    # ---- argparse

    def command(self):
        """What the program's parser is told, once for the whole program."""
        if self.d.command is None:
            self.d.command = Definitions(self.d)
        return self.d.command

    def new_parser(self, node):
        self.command()
        return self.core(T("parser"), "Null")

    def parser_add_argument(self, e, node, effect):
        self.command()

    def parser_add_argument_group(self, e, node, effect):
        return e

    def parser_parse_args(self, e, node, effect):
        self.command()
        given = self.one(node, 0, 1)
        t = T("args")
        if not given or isinstance(given[0], ast.Constant) and given[0].value is None \
                or ast.unparse(given[0]) == f"{ARGV}[1:]" and self.is_argv(given[0]):
            return self.op(t, "args.parse")
        return self.op(t, "args.parse", self.solid(self.expr(given[0])))

    def parser_error(self, e, node, effect):
        text = self.string(self.one(node)[0])
        self.pre.append(self.stmt({"Expr": self.op(NONE, "err.println", self.concat([self.str("error: "), text]))}))
        return self.op(T("never"), "sys.exit", self.int(2))

    def argument_of(self, e, node):
        """`args.name`"""
        a = self.command().found.get(node.attr)
        if a is None:
            raise Refused(node, f"the argument {node.attr}, which the parser is not told of")
        t = a["one"] or self.argument_type()
        t = T("list", [t]) if a["many"] else T("opt", [t]) if a["optional"] else t
        return self.op(t, "args.value", e, self.word(node.attr))

    def command_core(self):
        """Core's table of the arguments."""
        c = self.d.command
        if c is None:
            return None
        arguments = []
        for name, a in c.found.items():
            default = a["default"]
            if default is not None:
                default = self.expr(default)
                default = self.float(default, a["node"]) if a["one"] is FLOAT else default
            arguments.append({"name": name, "ty": a["one"] or T("str"), "short": a["short"], "long": a["long"], "help": a["help"],
                              "many": a["many"], "optional": a["optional"], "required": a["required"], "choices": a["choices"],
                              "default": default})
        return {"about": c.about, "arguments": arguments}


class Definitions:
    """The arguments of the program by the names that the program reads them under."""

    def __init__(self, declared):
        self.d = declared
        self.about, self.found = "", {}
        made = [n for n in ast.walk(declared.tree) if isinstance(n, ast.Call)]
        parsers = [n for n in made if declared.library(n.func) == PARSER]
        if len(parsers) > 1:
            raise Refused(parsers[1], "a second parser of the command line")
        told = [n for n in made if isinstance(n.func, ast.Attribute) and n.func.attr == "add_argument"]
        self.always(told)
        for n in told:
            for k in n.keywords:
                if k.arg is None:
                    raise Refused(n, "arguments of add_argument that are not written there")
        for k in parsers[0].keywords:
            if k.arg == "description":
                self.about = self.text(k.value)
        for n in sorted(told, key=lambda n: (str(getattr(n, "source", "")), n.lineno, n.col_offset)):
            self.add(n)

    def always(self, told):
        """Each has to be said whatever the program does, and once."""
        sure = set()
        for f in ast.walk(self.d.tree):
            if isinstance(f, (ast.FunctionDef, ast.Module)):
                sure |= {id(s.value) for s in f.body if isinstance(s, (ast.Expr, ast.Assign))}
        for n in told:
            if id(n) not in sure:
                raise Refused(n, "an argument that is defined in a loop or under a condition")

    def constant(self, node):
        """The value that stands for `node` before the program runs."""
        if isinstance(node, ast.Name):
            values = [s.value for s in self.d.body if isinstance(s, (ast.Assign, ast.AnnAssign)) and s.value is not None
                      and [ast.unparse(t) for t in (s.targets if isinstance(s, ast.Assign) else [s.target])] == [node.id]]
            if len(values) == 1:
                return self.constant(values[0])
        try:
            return ast.literal_eval(node)
        except ValueError:
            raise Refused(node, f"{ast.unparse(node)} for an argument, which only the running program knows") from None

    def text(self, node):
        return " ".join(str(self.constant(node)).split()) if not isinstance(node, ast.Name) or node.id != "__doc__" else ""

    def add(self, node):
        names = [self.constant(a) for a in node.args]
        options = {k.arg: k.value for k in node.keywords if k.arg not in SHOWN}
        shown = {k.arg: k.value for k in node.keywords if k.arg in SHOWN}
        words = [n[2:] for n in names if n.startswith("--")]
        letters = [n[1:] for n in names if n.startswith("-") and not n.startswith("--")]
        if len(words) > 1 or len(letters) > 1 or any(len(x) != 1 for x in letters) or (words or letters) and len(names) != len(words) + len(letters):
            raise Refused(node, f"the names {', '.join(names)} of one argument")
        name = self.constant(options.pop("dest")) if "dest" in options else (words or letters or names)[0].replace("-", "_")
        action = self.constant(options.pop("action")) if "action" in options else "store"
        kind = options.pop("type", None)
        kind = "str" if kind is None else kind.id if isinstance(kind, ast.Name) else ast.unparse(kind)
        many = self.constant(options.pop("nargs")) if "nargs" in options else None
        choices = [c for c in self.constant(options.pop("choices"))] if "choices" in options else []
        required = self.constant(options.pop("required")) if "required" in options else not (words or letters)
        default = options.pop("default", None)
        value = None if default is None else self.constant(default)
        if options:
            raise Refused(node, f"{next(iter(options))} of an argument")
        a = {"node": node, "short": letters[0] if letters else None, "long": words[0] if words else None,
             "help": self.text(shown["help"]).replace("%(default)s", str(value)) if "help" in shown else "",
             "many": many in ("*", "+"), "required": False, "optional": False, "choices": choices, "default": None}
        if action == "store_true" and kind == "str" and not choices and many is None and not value:
            a["one"] = BOOL
        elif action != "store" or kind not in KINDS:
            raise Refused(node, f"the action {action} of an argument" if action != "store" else f"the type {kind} of an argument")
        elif many not in (None, "?", "*", "+") or many == "?" and (words or letters):
            raise Refused(node, f"nargs={many!r} of an argument")
        elif choices and (kind != "str" or not all(isinstance(c, str) for c in choices)):
            raise Refused(node, "choices that are not texts")
        else:
            a["one"] = KINDS[kind]
            if a["many"]:
                a["required"] = many == "+" and required
                if value or value is None and not (many == "+" and required) and (words or letters):
                    raise Refused(node, "an argument of several values that has a default, or none")
            elif value is not None:
                if not isinstance(value, {"int": int, "float": (int, float), "str": str}[kind]) or isinstance(value, bool):
                    raise Refused(node, f"the default {value!r} for an argument that is a {kind}")
                a["default"] = ast.copy_location(ast.Constant(value), node)
            else:
                a["optional"] = not required or many == "?"
        if name in self.found:
            raise Refused(node, f"a second argument {name}")
        self.found[name] = a
