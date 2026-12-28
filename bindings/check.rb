require_relative 'rmojo'
raise unless RMojo.call("def add(a, b):\n    return a + b\n", 'add', 10, 32) == 42
raise unless RMojo.call("def answer():\n    return 42\n", 'answer') == 42
RMojo.load_file(File.join(__dir__, '../examples/math.rmojo'), 'total', 1) do |f|
  raise unless f.call(10) == 45 && f.call(1_000_000) == 499_999_500_000
  begin
    f.call(2**63)
    raise 'accepted overflow'
  rescue ArgumentError
  end
end
puts 'Ruby native calls passed'
