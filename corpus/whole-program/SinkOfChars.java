import java.io.IOException;
import java.io.StringWriter;
import java.io.Writer;

/** Writes characters one by one to a writer of its own, which collects them for another. */
public class SinkOfChars {
    static class Buffered extends Writer {
        private final Writer out;
        private final char[] buffer = new char[4];
        private int fill;

        Buffered(Writer out) {
            this.out = out;
        }

        @Override
        public void write(int c) throws IOException {
            if (fill > buffer.length - 1) {
                flush();
            }
            buffer[fill++] = (char) c;
        }

        @Override
        public void write(char[] from, int start, int count) throws IOException {
            for (int i = 0; i < count; i++) {
                write(from[start + i]);
            }
        }

        @Override
        public void flush() throws IOException {
            out.write(buffer, 0, fill);
            fill = 0;
        }

        @Override
        public void close() throws IOException {
            flush();
        }
    }

    public static void main(String[] args) throws IOException {
        StringWriter text = new StringWriter();
        Buffered out = new Buffered(text);
        out.write('[');
        for (int i = 0; i < 5; i++) {
            if (i > 0) {
                out.write(',');
            }
            out.write((char) ('a' + i));
        }
        out.write(']');
        out.flush();
        System.out.println(text);
    }
}
