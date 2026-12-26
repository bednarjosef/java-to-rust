package app;

import java.io.StringReader;
import org.luaj.vm2.Globals;
import org.luaj.vm2.LoadState;
import org.luaj.vm2.LuaError;
import org.luaj.vm2.LuaTable;
import org.luaj.vm2.LuaValue;
import org.luaj.vm2.Varargs;
import org.luaj.vm2.compiler.LuaC;
import org.luaj.vm2.lib.BaseLib;
import org.luaj.vm2.lib.MathLib;
import org.luaj.vm2.lib.OneArgFunction;
import org.luaj.vm2.lib.StringLib;
import org.luaj.vm2.lib.TableLib;

/** Runs Lua. */
public class Main {
    static class Twice extends OneArgFunction {
        @Override
        public LuaValue call(LuaValue x) {
            return x.mul(2);
        }
    }

    public static void main(String[] args) {
        Globals globals = new Globals();
        globals.load(new BaseLib());
        globals.load(new org.luaj.vm2.lib.PackageLib());
        globals.load(new TableLib());
        globals.load(new StringLib());
        globals.load(new MathLib());
        LoadState.install(globals);
        LuaC.install(globals);
        globals.set("twice", new Twice());
        String[] scripts = {
            "local t = {} for i = 1, 10 do t[i] = i * i end return #t, t[7], table.concat(t, ',')",
            "local function fib(n) if n < 2 then return n end return fib(n - 1) + fib(n - 2) end return fib(18)",
            "local s = 0 for k, v in pairs({a = 1, b = 2, 3}) do s = s + v end return s, twice(21), ('x'):rep(3)",
            "local mt = {__add = function(a, b) return a.v + b.v end} local a = setmetatable({v = 4}, mt) return a + setmetatable({v = 5}, mt)",
            "return string.format('%5d|%s|%x', 42, 'hi', 255), ('hello world'):gsub('o', '0'), string.find('abc', 'c')",
            "local ok, e = pcall(function() error('bad thing') end) return ok, e",
            "return 7 // 2",
            "return nil + 1",
        };
        for (String script : scripts) {
            try {
                Varargs out = globals.load(script, "script").invoke();
                StringBuilder line = new StringBuilder();
                for (int i = 1; i <= out.narg(); i++) {
                    line.append(out.arg(i).tojstring()).append(' ');
                }
                System.out.println(line);
            } catch (LuaError e) {
                System.out.println("error: " + e.getMessage());
            }
        }
    }
}
