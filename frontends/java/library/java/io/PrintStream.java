package library.java.io;

import java.io.IOException;
import java.util.Arrays;

/** Writes the texts of values to a stream, or to where the program prints. */
public class PrintStream extends OutputStream {
    public static final PrintStream OUT = new PrintStream(false);
    public static final PrintStream ERR = new PrintStream(true);

    /** Where it writes, or null where that is what the program prints. */
    private final OutputStream to;
    private final boolean aside;
    private boolean trouble;

    private PrintStream(boolean aside) {
        this.to = null;
        this.aside = aside;
    }

    public PrintStream(OutputStream to) {
        this.to = to;
        this.aside = false;
    }

    public PrintStream(OutputStream to, boolean flushing) {
        this(to);
    }

    public PrintStream(OutputStream to, boolean flushing, String charset) {
        this(to);
    }

    @Override
    public void write(int b) {
        if (to == null) {
            print((char) (b & 0xff));
            return;
        }
        try {
            to.write(b);
        } catch (IOException e) {
            trouble = true;
        }
    }

    @Override
    public void write(byte[] from, int start, int count) {
        if (to == null) {
            print(new String(Arrays.copyOfRange(from, start, start + count)));
            return;
        }
        try {
            to.write(from, start, count);
        } catch (IOException e) {
            trouble = true;
        }
    }

    @Override
    public void write(byte[] all) {
        write(all, 0, all.length);
    }

    public void print(String value) {
        if (to != null) {
            write(String.valueOf(value).getBytes());
        } else if (aside) {
            System.err.print(value);
        } else {
            System.out.print(value);
        }
    }

    public void print(boolean value) {
        print(String.valueOf(value));
    }

    public void print(char value) {
        print(String.valueOf(value));
    }

    public void print(int value) {
        print(String.valueOf(value));
    }

    public void print(long value) {
        print(String.valueOf(value));
    }

    public void print(double value) {
        print(String.valueOf(value));
    }

    public void print(char[] value) {
        print(new String(value));
    }

    public void print(Object value) {
        print(String.valueOf(value));
    }

    public void println() {
        print("\n");
    }

    public void println(String value) {
        print(value + "\n");
    }

    public void println(boolean value) {
        print(value + "\n");
    }

    public void println(char value) {
        print(value + "\n");
    }

    public void println(int value) {
        print(value + "\n");
    }

    public void println(long value) {
        print(value + "\n");
    }

    public void println(double value) {
        print(value + "\n");
    }

    public void println(char[] value) {
        print(new String(value) + "\n");
    }

    public void println(Object value) {
        print(value + "\n");
    }

    public PrintStream printf(String form, Object... values) {
        print(String.format(form, values));
        return this;
    }

    public PrintStream format(String form, Object... values) {
        print(String.format(form, values));
        return this;
    }

    public PrintStream append(CharSequence text) {
        print(String.valueOf(text));
        return this;
    }

    public PrintStream append(char c) {
        print(c);
        return this;
    }

    public boolean checkError() {
        return trouble;
    }

    @Override
    public void flush() {}

    @Override
    public void close() {
        if (to != null) {
            try {
                to.close();
            } catch (IOException e) {
                trouble = true;
            }
        }
    }
}
