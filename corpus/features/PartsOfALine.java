// One part of a line, right where the line is split: as a value, in a choice, as a number, and how many
// parts there are.
public class PartsOfALine {
    static String first(String line) {
        return line.split(",")[0];
    }

    static String word(String line, int i) {
        return line.split(" ").length <= i ? "-" : line.split(" ")[i];
    }

    static int number(String setting) {
        return Integer.parseInt(setting.split("=")[1].trim());
    }

    public static void main(String[] args) {
        String line = args.length > 0 ? args[0] : "a,b,c d e";
        System.out.println(line.split(",")[1] + first(line) + word(line, 2) + word(line, 7));
        String third = line.contains("x") ? "none" : line.split(",")[2];
        System.out.println(third + " " + number("size = 12") + " " + line.split(",").length);
        System.out.println(line.contains("x") ? "none" : line.split(" ")[1].toUpperCase());
        char c = line.split(" ")[2].charAt(0);
        System.out.println(c + word(third, 1));
    }
}
