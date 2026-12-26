import java.util.ArrayList;
import java.util.List;

/** Failures that change what is known of the place they come from, which a port knows nothing of. */
public class WhereItWas {
    static class Invalid extends RuntimeException {
        private final int code;

        Invalid(String message, int code) {
            super(message);
            this.code = code;
        }

        @Override
        public synchronized Throwable fillInStackTrace() {
            super.fillInStackTrace();
            List<StackTraceElement> kept = new ArrayList<>();
            for (StackTraceElement place : getStackTrace()) {
                if (place.getClassName().equals("Checks")) {
                    continue;
                }
                kept.add(place);
            }
            setStackTrace(kept.toArray(new StackTraceElement[0]));
            return this;
        }
    }

    static class Quick extends Exception {
        Quick(String message) {
            super(message);
        }

        @Override
        public Throwable fillInStackTrace() {
            return this;
        }
    }

    static int half(int n) throws Quick {
        if (n < 0) {
            throw new Invalid("below zero: " + n, 3);
        }
        if (n % 2 == 1) {
            throw new Quick("odd: " + n);
        }
        return n / 2;
    }

    static boolean fromAfar(Throwable e) {
        for (StackTraceElement place : e.getStackTrace()) {
            if (place.getClassName().startsWith("com.afar.")) {
                return true;
            }
        }
        return false;
    }

    static boolean hasParser() {
        try {
            Class.forName("com.afar.Parser");
            return true;
        } catch (ClassNotFoundException e) {
            System.out.println("no " + e.getMessage());
            return false;
        }
    }

    public static void main(String[] args) {
        for (int n : new int[] {8, 7, -2}) {
            try {
                System.out.println(half(n));
            } catch (Quick e) {
                System.out.println(e.getMessage());
            } catch (Invalid e) {
                System.out.println(e.getMessage() + ", code " + e.code + (fromAfar(e) ? ", from afar" : ""));
            }
        }
        System.out.println(hasParser() ? "parses" : "reads lines");
    }
}
