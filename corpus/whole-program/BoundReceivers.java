import java.util.*;
import java.util.function.*;

public class BoundReceivers {
    static int made;

    static class Count {
        int n;

        Count() {
            made++;
        }

        int up() {
            return ++n;
        }
    }

    static Count make() {
        System.out.println("make");
        return new Count();
    }

    Count field = new Count();

    public static void main(String[] args) {
        IntSupplier a = new Count()::up;
        System.out.println(a.getAsInt() + a.getAsInt() + " " + made);
        Supplier<Integer> b = make()::up;
        System.out.println(b.get() + b.get() + " " + made);
        BoundReceivers o = new BoundReceivers();
        IntSupplier c = o.field::up;
        c.getAsInt();
        o.field = new Count();
        System.out.println(c.getAsInt() + " " + o.field.up() + " " + made);
    }
}
