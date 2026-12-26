import java.util.*;
import java.util.function.*;

public class SameNames {
    static final class Shot { final String kind; final int speed; Shot(String kind, int speed) { this.kind = kind; this.speed = speed; } }
    static final class Data { final String shot; final int width; Data(String shot, int width) { this.shot = shot; this.width = width; } }
    static final class Field {
        final Data data; int x; final List<String> log = new ArrayList<>();
        Field(Data data) { this.data = data; }
        void step() {
            Shot shot = data.shot != null ? shot(data.shot) : null;
            if (shot != null) { x += shot.speed; }
            if (data.shot != null) {
                Shot launched = shot(data.shot);
                log.add(launched.kind + x);
                x -= shot(data.shot).speed / 2;
            }
        }
    }
    static Shot shot(String name) {
        if (name.isEmpty()) { throw new IllegalArgumentException("no name"); }
        return new Shot(name, name.length() * 3);
    }
    static IntUnaryOperator pick(Field field, Data other) {
        IntUnaryOperator turn;
        if (other != null) {
            int by = other.width;
            turn = v -> v + by;
        } else {
            turn = v -> v - field.x;
        }
        return v -> turn.applyAsInt(v) * 2;
    }
    static void hit(int times, Field field, Data other, List<Integer> out) {
        IntUnaryOperator turn;
        if (other != null) {
            int by = other.width;
            turn = v -> v + by;
        } else {
            turn = v -> v - field.data.width;
        }
        for (int i = 0; i < times; i++) { out.add(turn.applyAsInt(i)); }
    }
    public static void main(String[] args) {
        List<Field> fields = new ArrayList<>();
        fields.add(new Field(new Data("arrow", 2)));
        fields.add(new Field(new Data(null, 5)));
        List<Integer> out = new ArrayList<>();
        for (int i = 0; i < 3; i++) for (Field f : fields) { f.step(); hit(i, f, i % 2 == 0 ? f.data : null, out); }
        for (Field f : fields) System.out.println(f.x + " " + f.log + " " + pick(f, null).applyAsInt(4) + " " + pick(f, f.data).applyAsInt(4));
        System.out.println(out);
    }
}
