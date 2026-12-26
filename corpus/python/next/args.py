import argparse
import sys


def build_parser():
    parser = argparse.ArgumentParser(description="Greets people.")
    parser.add_argument("names", nargs="+", help="whom to greet")
    parser.add_argument("-n", "--times", type=int, default=1, help="how often")
    parser.add_argument("--greeting", default="Hello", choices=["Hello", "Hi"])
    parser.add_argument("--output-file")
    parser.add_argument("-v", "--verbose", action="store_true")
    parser.add_argument("--scale", type=float, default=0.5)
    return parser


def main():
    args = build_parser().parse_args()
    if args.times < 1:
        print("bad", file=sys.stderr)
        return 2
    for name in args.names:
        for _ in range(args.times):
            print(f"{args.greeting}, {name}!")
    if args.output_file:
        print("to", args.output_file.upper())
    if args.verbose:
        print(len(args.names), args.scale * 2)
    return 0


if __name__ == "__main__":
    sys.exit(main())
