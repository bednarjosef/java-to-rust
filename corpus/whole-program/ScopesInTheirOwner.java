import java.util.HashMap;
import java.util.Map;

/** An object that makes the first of the scopes it owns when it is made itself, and the others later. */
public class ScopesInTheirOwner {
    static final class Scope {
        private final Scope outer;
        private final Map<String, Integer> values = new HashMap<>();

        Scope(Scope outer) {
            this.outer = outer;
        }

        void define(String name, int value) {
            values.put(name, value);
        }

        int find(String name) {
            for (Scope scope = this; scope != null; scope = scope.outer) {
                Integer value = scope.values.get(name);
                if (value != null) {
                    return value;
                }
            }
            throw new IllegalArgumentException("no " + name);
        }
    }

    static final class Machine {
        private final Scope globals = new Scope(null);
        private int calls;

        Machine(int limit) {
            globals.define("limit", limit);
        }

        int count(String name, int depth, Scope around) {
            calls++;
            Scope inner = new Scope(around);
            inner.define(name, depth);
            if (depth >= inner.find("limit")) {
                return inner.find(name) + globals.find("limit");
            }
            return inner.find(name) + count(name + depth % 2, depth + 1, inner);
        }
    }

    public static void main(String[] args) {
        Machine machine = new Machine(6);
        System.out.println(machine.count("a", 0, machine.globals));
        machine.globals.define("limit", 3);
        System.out.println(machine.count("b", 1, machine.globals) + " in " + machine.calls + " calls");
        try {
            machine.globals.find("c");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
