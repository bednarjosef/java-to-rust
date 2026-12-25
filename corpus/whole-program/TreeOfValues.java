import java.util.ArrayList;
import java.util.Iterator;
import java.util.List;

/** Values that hold others: a text each way, and one kind that stands for itself. */
public class TreeOfValues {
    static abstract class Value {
        boolean isArray() {
            return false;
        }

        Array asArray() {
            throw new UnsupportedOperationException("not an array: " + this);
        }
    }

    static class Text extends Value {
        final String text;

        Text(String text) {
            this.text = text;
        }

        @Override
        public String toString() {
            return text;
        }
    }

    static class Number extends Value {
        final String digits;

        Number(String digits) {
            this.digits = digits;
        }

        @Override
        public String toString() {
            return "#" + digits;
        }
    }

    static class Array extends Value implements Iterable<Value> {
        final List<Value> values = new ArrayList<>();

        Array add(Value v) {
            values.add(v);
            return this;
        }

        Value get(int i) {
            return values.get(i);
        }

        @Override
        boolean isArray() {
            return true;
        }

        @Override
        Array asArray() {
            return this;
        }

        @Override
        public Iterator<Value> iterator() {
            final Iterator<Value> inner = values.iterator();
            return new Iterator<Value>() {
                public boolean hasNext() {
                    return inner.hasNext();
                }

                public Value next() {
                    return inner.next();
                }
            };
        }

        @Override
        public String toString() {
            return values.toString();
        }
    }

    static Value value(int i) {
        return new Number(Integer.toString(i));
    }

    static Value value(String s) {
        return s == null ? new Text("null") : new Text(s);
    }

    public static void main(String[] args) {
        Array all = new Array().add(value(1)).add(value("x")).add(new Array().add(value(2)));
        for (Value v : all) {
            System.out.println(v + " " + v.isArray());
        }
        System.out.println(all.get(2).asArray().get(0));
        try {
            all.get(0).asArray();
        } catch (UnsupportedOperationException e) {
            System.out.println(e.getMessage());
        }
    }
}
