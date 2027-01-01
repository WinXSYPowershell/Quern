use std::collections::HashMap;
use crate::errors::SyntaxError;
use crate::instructions::{Instruction, Program, ArithmeticOp, ComparisonOp, GuiWidget};

// --- Parser Implementation ---


pub struct Parser {
    tokens: Vec<String>,
    pos: usize,
    line_map: Vec<usize>, // Maps token index to line number
    source_lines: Vec<String>, // Stores original lines for error reporting
}

impl Parser {
    pub fn is_variable(s: &str) -> bool {
        s.starts_with('@') && s.ends_with('@') && s.len() > 2
    }

    pub fn new(input: &str) -> Self {
        let mut tokens = Vec::new();
        let mut line_map = Vec::new();
        let source_lines: Vec<String> = input.lines().map(|l| l.to_string()).collect();

        for (line_idx, line) in input.lines().enumerate() {
            let line_num = line_idx + 1;
            
            // Skip comment lines (lines starting with //)
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            
            let mut current_token = String::new();
            let mut in_quotes = false;

            for c in line.chars() {
                match c {
                    '"' => {
                        in_quotes = !in_quotes;
                    }
                    ' ' if !in_quotes => {
                        if !current_token.is_empty() {
                            tokens.push(current_token.clone());
                            line_map.push(line_num);
                            current_token.clear();
                        }
                    }
                    '{' if !in_quotes => {
                        if !current_token.is_empty() {
                            tokens.push(current_token.clone());
                            line_map.push(line_num);
                            current_token.clear();
                        }
                        tokens.push("{".to_string());
                        line_map.push(line_num);
                    }
                    '}' if !in_quotes => {
                        if !current_token.is_empty() {
                            tokens.push(current_token.clone());
                            line_map.push(line_num);
                            current_token.clear();
                        }
                        tokens.push("}".to_string());
                        line_map.push(line_num);
                    }
                    _ => {
                        current_token.push(c);
                    }
                }
            }
            if !current_token.is_empty() {
                tokens.push(current_token);
                line_map.push(line_num);
            }
        }

        Parser {
            tokens,
            pos: 0,
            line_map,
            source_lines,
        }
    }

    fn get_current_line_info(&self) -> (usize, String) {
        if self.pos < self.line_map.len() {
            let line_num = self.line_map[self.pos];
            let line_content = if line_num > 0 && line_num <= self.source_lines.len() {
                self.source_lines[line_num - 1].clone()
            } else {
                "Unknown Line".to_string()
            };
            (line_num, line_content)
        } else {
            (self.source_lines.len(), "EOF".to_string())
        }
    }

    fn create_error(&self, name: &str, code: u32, token: &str) -> SyntaxError {
        let (line_num, source_line) = self.get_current_line_info();
        SyntaxError {
            error_name: name.to_string(),
            error_code: code,
            line_number: line_num,
            source_line,
            token_content: token.to_string(),
        }
    }

    /// 判断一个token是否是指令关键字
    fn is_keyword(token: &str) -> bool {
        matches!(token, "crt" | "psh" | "pop" | "out" | "otn" | "del" | "fnc" | "cal" | "jmp" | "hcl" | "skt" | "snd" | "rcv" | "cls" | "gui" | "pip" | "inp" | "arg" | "fle" | "shm" | "jsn" | "clp" | "ldl" | "lib" | "stp" | "rad")
    }

    /// 解析 GUI 窗口块：tit/lbl/btn/txt 等控件命令
    /// 返回 (标题, 控件列表)
    fn parse_gui_block(&mut self) -> Result<(String, Vec<GuiWidget>), String> {
        let mut title = String::from("Quern Window");
        let mut widgets = Vec::new();

        while self.pos < self.tokens.len() {
            let cmd = self.tokens[self.pos].clone();
            let _current_line = self.line_map[self.pos];

            if cmd == "}" {
                self.pos += 1;
                return Ok((title, widgets));
            }

            match cmd.as_str() {
                "tit" => {
                    self.consume("tit")?;
                    let title_val = self.next_arg()?;
                    title = title_val;
                }
                "lbl" => {
                    self.consume("lbl")?;
                    let text = self.next_arg()?;
                    widgets.push(GuiWidget::Label { text });
                }
                "btn" => {
                    self.consume("btn")?;
                    let label = self.next_arg()?;
                    let var_ref = self.next_arg()?;
                    // 提取变量名: @var@ -> var
                    let var_name = if Self::is_variable(&var_ref) {
                        var_ref[1..var_ref.len()-1].to_string()
                    } else {
                        var_ref
                    };
                    widgets.push(GuiWidget::Button { label, var_name });
                }
                "txt" => {
                    self.consume("txt")?;
                    let placeholder = self.next_arg()?;
                    let var_ref = self.next_arg()?;
                    let var_name = if Self::is_variable(&var_ref) {
                        var_ref[1..var_ref.len()-1].to_string()
                    } else {
                        var_ref
                    };
                    widgets.push(GuiWidget::TextInput { placeholder, var_name });
                }
                _ => {
                    return Err(format!("Unknown GUI command: {}", cmd));
                }
            }
        }

        Err("Unmatched braces in GUI block: expected '}'".to_string())
    }

    /// 解析 fle 指令，返回 FileRead / FileWrite / FileWriteAt
    fn parse_fle_instruction(&mut self) -> Result<Instruction, String> {
        let first = self.next_arg()?;

        if first == "wrt" {
            // 预读第二个 token 判断是"栈写"还是"头部/尾部操作"
            if self.pos >= self.tokens.len() {
                return Err("Unexpected end of input after 'wrt'".to_string());
            }
            let second = self.tokens[self.pos].clone();

            if second == "hed" || second == "tal" {
                let position = self.next_arg()?;              // hed / tal
                let action = self.next_arg()?;                // rep / nre
                if action != "rep" && action != "nre" {
                    return Err(format!("Invalid file action: {}. Use 'rep' or 'nre'.", action));
                }
                let path = self.next_arg()?;
                let content_token = self.next_arg()?;
                let content_is_var = Self::is_variable(&content_token);
                let content = if content_is_var {
                    content_token[1..content_token.len() - 1].to_string()
                } else {
                    content_token
                };
                Ok(Instruction::FileWriteAt {
                    position,
                    action,
                    path,
                    content: (content, content_is_var),
                })
            } else if Self::is_variable(&second) {
                let stack_ref = self.next_arg()?;             // @stack@
                let stack_name = stack_ref[1..stack_ref.len() - 1].to_string();
                let path = self.next_arg()?;
                let mode = self.next_arg()?;
                if mode != "lne" && mode != "nle" {
                    return Err(format!("Invalid file mode: {}. Use 'lne' or 'nle'.", mode));
                }
                Ok(Instruction::FileWrite { stack: stack_name, path, mode })
            } else {
                Err(format!("Invalid file write target: {}", second))
            }
        } else {
            // 读模式：fle "path" @stack@ mode
            let path = first;
            let stack_ref = self.next_arg()?;
            let stack_name = if Self::is_variable(&stack_ref) {
                stack_ref[1..stack_ref.len() - 1].to_string()
            } else {
                stack_ref
            };
            let mode = self.next_arg()?;
            if mode != "lne" && mode != "nle" {
                return Err(format!("Invalid file mode: {}. Use 'lne' or 'nle'.", mode));
            }
            Ok(Instruction::FileRead { path, stack: stack_name, mode })
        }
    }

        /// 解析 shm 指令
    fn parse_shm_instruction(&mut self) -> Result<Instruction, String> {
        let sub = self.next_arg()?;
        match sub.as_str() {
            "crt" => {
                let size = self.next_arg()?;
                Ok(Instruction::ShmCreate { size })
            }
            "rad" => {
                let stack_ref = self.next_arg()?;
                let stack = if Self::is_variable(&stack_ref) {
                    stack_ref[1..stack_ref.len() - 1].to_string()
                } else {
                    stack_ref
                };
                Ok(Instruction::ShmRead { stack })
            }
            "wrt" => {
                let stack_ref = self.next_arg()?;
                let stack = if Self::is_variable(&stack_ref) {
                    stack_ref[1..stack_ref.len() - 1].to_string()
                } else {
                    stack_ref
                };
                Ok(Instruction::ShmWrite { stack })
            }
            "del" => Ok(Instruction::ShmDelete),
            _ => Err(format!("Unknown shm sub-command: {}", sub)),
        }
    }

        /// 解析 jsn 指令：写模式或 rad 读模式
    fn parse_jsn_instruction(&mut self) -> Result<Instruction, String> {
        let path = self.next_arg()?;

        if self.pos < self.tokens.len() {
            let next = self.tokens[self.pos].clone();

            if next == "rad" {
                self.pos += 1;
                let json_path = self.next_arg()?;
                let stack_ref = self.next_arg()?;
                let stack = if Self::is_variable(&stack_ref) {
                    stack_ref[1..stack_ref.len() - 1].to_string()
                } else {
                    stack_ref
                };
                return Ok(Instruction::JsonRead { path, json_path, stack });
            }

            // 写模式下，若紧跟 @xxx@ 则视为显式栈名
            if Self::is_variable(&next) {
                self.pos += 1;
                let stack = next[1..next.len() - 1].to_string();
                return Ok(Instruction::JsonWrite { path, stack: Some(stack) });
            }
        }

        Ok(Instruction::JsonWrite { path, stack: None })
    }

    /// 解析 clp 指令
    fn parse_clp_instruction(&mut self) -> Result<Instruction, String> {
        let sub = self.next_arg()?;
        match sub.as_str() {
            "itm" => {
                let idx_token = self.next_arg()?;
                let index: usize = idx_token.parse().map_err(|_| {
                    format!(
                        "Invalid clipboard index: {} (expected a positive integer)",
                        idx_token
                    )
                })?;
                let stack_ref = self.next_arg()?;
                let stack = if Self::is_variable(&stack_ref) {
                    stack_ref[1..stack_ref.len() - 1].to_string()
                } else {
                    stack_ref
                };
                Ok(Instruction::ClipboardRead { index, stack })
            }
            "wrt" => {
                let src_token = self.next_arg()?;
                let is_var = Self::is_variable(&src_token);
                let content = if is_var {
                    src_token[1..src_token.len() - 1].to_string()
                } else {
                    src_token.trim_matches('"').to_string()
                };
                Ok(Instruction::ClipboardWrite { source: (content, is_var) })
            }
            _ => Err(format!("Unknown clp sub-command: {}", sub)),
        }
    }

        /// 解析 ldl 指令：ldl "path.so" / ldl @var@
    fn parse_ldl_instruction(&mut self) -> Result<Instruction, String> {
        let path_token = self.next_arg()?;
        let is_var = Self::is_variable(&path_token);
        let content = if is_var {
            path_token[1..path_token.len() - 1].to_string()
        } else {
            path_token.trim_matches('"').to_string()
        };
        Ok(Instruction::LoadLibrary { path: (content, is_var) })
    }

    /// 解析 lib 指令：lib run "func" arg1 arg2 ...
    fn parse_lib_instruction(&mut self) -> Result<Instruction, String> {
        self.consume("run")
            .map_err(|_| "Expected 'run' after 'lib'".to_string())?;

        let func_token = self.next_arg()?;
        let func_is_var = Self::is_variable(&func_token);
        let func = if func_is_var {
            func_token[1..func_token.len() - 1].to_string()
        } else {
            func_token.trim_matches('"').to_string()
        };

        // 收集剩余参数，直到遇到关键字或 '}' 或 EOF
        let mut args = Vec::new();
        while self.pos < self.tokens.len() {
            let next = self.tokens[self.pos].clone();
            if Self::is_keyword(&next) || next == "}" {
                break;
            }
            let arg_token = self.next_arg()?;
            let arg_is_var = Self::is_variable(&arg_token);
            let arg_content = if arg_is_var {
                arg_token[1..arg_token.len() - 1].to_string()
            } else {
                arg_token.trim_matches('"').to_string()
            };
            args.push((arg_content, arg_is_var));
        }

        Ok(Instruction::LibCall { func: (func, func_is_var), args })
    }

    /// 解析 stp 指令：stp "函数名" / stp @var@ / stp all / stp ret <code>
    fn parse_stp_instruction(&mut self) -> Result<Instruction, String> {
        let token = self.next_arg()?;

        // stp ret <code> — 返回码形式
        if token == "ret" {
            let code_token = self.next_arg()?;
            let code_is_var = Self::is_variable(&code_token);
            let code = if code_is_var {
                code_token[1..code_token.len() - 1].to_string()
            } else {
                code_token.trim_matches('"').to_string()
            };
            return Ok(Instruction::StopReturn { code: (code, code_is_var) });
        }

        let is_var = Self::is_variable(&token);
        let content = if is_var {
            token[1..token.len() - 1].to_string()
        } else {
            token.trim_matches('"').to_string()
        };
        Ok(Instruction::Stop { target: (content, is_var) })
    }

    /// 解析 rad 指令：rad ret "函数名" @stack@
    fn parse_rad_instruction(&mut self) -> Result<Instruction, String> {
        let sub = self.next_arg()?;
        if sub != "ret" {
            return Err(format!("Unknown rad sub-command: {}", sub));
        }
        let func_token = self.next_arg()?;
        let func_is_var = Self::is_variable(&func_token);
        let func = if func_is_var {
            func_token[1..func_token.len() - 1].to_string()
        } else {
            func_token.trim_matches('"').to_string()
        };
        let stack_ref = self.next_arg()?;
        let stack = if Self::is_variable(&stack_ref) {
            stack_ref[1..stack_ref.len() - 1].to_string()
        } else {
            stack_ref
        };
        Ok(Instruction::ReadReturn { func: (func, func_is_var), stack })
    }



    /// 解析函数体块，返回 (指令列表, 行号列表)
    fn parse_block_with_lines(
        &mut self,
        functions: &mut HashMap<String, Vec<Instruction>>,
        function_line_numbers: &mut HashMap<String, Vec<usize>>,
    ) -> Result<(Vec<Instruction>, Vec<usize>), String> {
        let mut block_instrs = Vec::new();
        let mut block_line_numbers = Vec::new();

        while self.pos < self.tokens.len() {
            let cmd = self.tokens[self.pos].clone();
            let current_line = self.line_map[self.pos];

            if cmd == "}" {
                self.pos += 1;
                return Ok((block_instrs, block_line_numbers));
            }

            match cmd.as_str() {
                "crt" => {
                    self.consume("crt")?;
                    let name = self.next_arg()?;
                    block_instrs.push(Instruction::CreateStack(name));
                    block_line_numbers.push(current_line);
                }
                "psh" => {
                    self.consume("psh")?;
                    let stack_ref = self.next_arg()?;
                    let next_token = if self.pos < self.tokens.len() {
                        self.tokens[self.pos].clone()
                    } else {
                        String::new()
                    };

                    if next_token == "+" || next_token == "-" || next_token == "*" || next_token == "/" {
                        let op_str = self.next_arg()?;
                        let val_token = self.next_arg()?;
                        let op = ArithmeticOp::from_str(&op_str).map_err(|_| {
                            self.create_error("InvalidOperator", 1006, &op_str).to_string()
                        })?;
                        let stack_name = if Self::is_variable(&stack_ref) {
                            stack_ref[1..stack_ref.len()-1].to_string()
                        } else {
                            stack_ref
                        };
                        block_instrs.push(Instruction::Arithmetic { stack: stack_name, operator: op, value: val_token });
                        block_line_numbers.push(current_line);
                    } else {
                        let val_token = self.next_arg()?;
                        let is_var = Self::is_variable(&val_token);
                        let val_content = if is_var { val_token[1..val_token.len()-1].to_string() } else { val_token };
                        block_instrs.push(Instruction::Push(stack_ref, (val_content, is_var)));
                        block_line_numbers.push(current_line);
                    }
                }
                "pop" => {
                    self.consume("pop")?;
                    let stack = self.next_arg()?;
                    block_instrs.push(Instruction::Pop(stack));
                    block_line_numbers.push(current_line);
                }
                "out" => {
                    self.consume("out")?;
                    let id_token = self.next_arg()?;
                    let is_var = Self::is_variable(&id_token);
                    let id_content = if is_var { id_token[1..id_token.len()-1].to_string() } else { id_token };
                    block_instrs.push(Instruction::Out((id_content, is_var)));
                    block_line_numbers.push(current_line);
                }
                "otn" => {
                    self.consume("otn")?;
                    block_instrs.push(Instruction::PrintNewLine);
                    block_line_numbers.push(current_line);
                }
                "del" => {
                    self.consume("del")?;
                    let name = self.next_arg()?;
                    block_instrs.push(Instruction::DeleteStack(name));
                    block_line_numbers.push(current_line);
                }
                "fnc" => {
                    self.consume("fnc")?;
                    let func_name = self.next_arg()?;
                    self.expect("{")?;
                    let (body, body_lines) = self.parse_block_with_lines(functions, function_line_numbers)?;
                    functions.insert(func_name.clone(), body);
                    function_line_numbers.insert(func_name, body_lines);
                }
                "cal" => {
                    self.consume("cal")?;
                    let func_name = self.next_arg()?;
                    block_instrs.push(Instruction::CallFunction(func_name));
                    block_line_numbers.push(current_line);
                }
                "jmp" => {
                    self.consume("jmp").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;

                    let left_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let left_is_var = Self::is_variable(&left_token);
                    let left_content = if left_is_var {
                        left_token[1..left_token.len()-1].to_string()
                    } else {
                        left_token
                    };

                    let right_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let right_is_var = Self::is_variable(&right_token);
                    let right_content = if right_is_var {
                        right_token[1..right_token.len()-1].to_string()
                    } else {
                        right_token
                    };

                    let op_str = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let op = ComparisonOp::from_str(&op_str).map_err(|_| {
                        self.create_error("InvalidOperator", 1006, &op_str).to_string()
                    })?;

                    self.consume("cal").map_err(|_| self.create_error("MissingCalKeyword", 1007, &cmd).to_string())?;
                    let target_func = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;

                    block_instrs.push(Instruction::ConditionalJump {
                        left_stack: (left_content, left_is_var),
                        right_stack: (right_content, right_is_var),
                        op,
                        target_func,
                    });
                    block_line_numbers.push(current_line);
                }
                "hcl" => {
                    self.consume("hcl").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let module_func = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;

                    let parts: Vec<&str> = module_func.splitn(2, '.').collect();
                    if parts.len() != 2 {
                        return Err(format!("Invalid hcl syntax: {}", module_func));
                    }
                    let module = parts[0].to_string();
                    let func = parts[1].to_string();

                    let mut args = Vec::new();
                    while self.pos < self.tokens.len() {
                        let next = &self.tokens[self.pos];
                        if Self::is_keyword(next) || next == "}" {
                            break;
                        }
                        args.push(self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?);
                    }

                    block_instrs.push(Instruction::HostCall { module, func, args });
                    block_line_numbers.push(current_line);
                }
                "skt" => {
                    self.consume("skt").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let stack_ref = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let protocol = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let address = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let port_str = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let port: u16 = port_str.parse().map_err(|_| {
                        self.create_error("InvalidPortNumber", 1009, &port_str).to_string()
                    })?;
                    block_instrs.push(Instruction::Socket {
                        stack: stack_ref,
                        protocol,
                        address,
                        port,
                    });
                    block_line_numbers.push(current_line);
                }
                "snd" => {
                    self.consume("snd").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    block_instrs.push(Instruction::Send { stack });
                    block_line_numbers.push(current_line);
                }
                "rcv" => {
                    self.consume("rcv").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    block_instrs.push(Instruction::Receive { stack });
                    block_line_numbers.push(current_line);
                }
                "cls" => {
                    self.consume("cls").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    block_instrs.push(Instruction::Close { stack });
                    block_line_numbers.push(current_line);
                }
                "pip" => {
                    self.consume("pip").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let source = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    block_instrs.push(Instruction::Pipe { source, stack });
                    block_line_numbers.push(current_line);
                }
                // === inp 指令解析（函数体内） ===
                "inp" => {
                    self.consume("inp").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    // 读取提示源：@变量@ 或 "字面量字符串"
                    let prompt_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    let prompt_is_var = Self::is_variable(&prompt_token);
                    let prompt_content = if prompt_is_var {
                        prompt_token[1..prompt_token.len()-1].to_string()
                    } else {
                        // 去掉引号
                        prompt_token.trim_matches('"').to_string()
                    };
                    // 读取目标栈名
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    block_instrs.push(Instruction::Input {
                        prompt_source: (prompt_content, prompt_is_var),
                        stack,
                    });
                    block_line_numbers.push(current_line);
                }
                "arg" => {
                    self.consume("arg").map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let stack_ref = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd).to_string())?;
                    // 去除 @ 变量包裹符，获取纯栈名
                    let stack_name = if Self::is_variable(&stack_ref) {
                        stack_ref[1..stack_ref.len()-1].to_string()
                    } else {
                        stack_ref
                    };
                    block_instrs.push(Instruction::Arg(stack_name));
                    block_line_numbers.push(current_line);
                }
                "fle" => {
                    self.consume("fle")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_fle_instruction()
                        .map_err(|e| self.create_error("FileParseError", 1015, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }

                "shm" => {
                    self.consume("shm")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_shm_instruction()
                        .map_err(|e| self.create_error("ShmParseError", 1016, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }
                "jsn" => {
                    self.consume("jsn")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_jsn_instruction()
                        .map_err(|e| self.create_error("JsonParseError", 1017, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }
                "clp" => {
                    self.consume("clp")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_clp_instruction()
                        .map_err(|e| self.create_error("ClipboardParseError", 1018, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }
                                "ldl" => {
                    self.consume("ldl")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_ldl_instruction()
                        .map_err(|e| self.create_error("LibraryParseError", 1019, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }
                "lib" => {
                    self.consume("lib")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_lib_instruction()
                        .map_err(|e| self.create_error("LibraryParseError", 1019, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }
                "stp" => {
                    self.consume("stp")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_stp_instruction()
                        .map_err(|e| self.create_error("StopParseError", 1020, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }
                "rad" => {
                    self.consume("rad")
                        .map_err(|_| self.create_error("MissingArgument", 1001, &cmd).to_string())?;
                    let instr = self.parse_rad_instruction()
                        .map_err(|e| self.create_error("ReturnParseError", 1021, &e).to_string())?;
                    block_instrs.push(instr);
                    block_line_numbers.push(current_line);
                }

                _ => {
                    return Err(format!("Unknown command in block: {}", cmd));
                }
            }
        }

        Err("Unmatched braces: expected '}'".to_string())
    }

    pub fn parse(mut self) -> Result<Program, SyntaxError> {
        let mut instructions = Vec::new();
        let mut instruction_line_numbers = Vec::new();
        let mut functions = HashMap::new();
        let mut function_line_numbers = HashMap::new();

        while self.pos < self.tokens.len() {
            let cmd = self.tokens[self.pos].clone();
            let current_line = self.line_map[self.pos];

            match cmd.as_str() {
                // ============================================================
                // GUI 指令：gui crt wdw{ ... }
                // ============================================================
                "gui" => {
                    self.consume("gui").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    self.consume("crt").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let wdw_name = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    // wdw_name 应该是 "wdw"，但可以扩展支持多个窗口名
                    if wdw_name != "wdw" {
                        return Err(self.create_error("ExpectedWdwKeyword", 1010, &wdw_name));
                    }
                    self.expect("{").map_err(|_| self.create_error("MissingBrace", 1004, &cmd))?;
                    let (title, widgets) = self.parse_gui_block().map_err(|e| self.create_error("GuiBlockParseError", 1011, &e))?;
                    instructions.push(Instruction::GuiCreate { title, widgets });
                    instruction_line_numbers.push(current_line);
                }
                "crt" => {
                    self.consume("crt").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let name = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::CreateStack(name));
                    instruction_line_numbers.push(current_line);
                }
                "psh" => {
                    self.consume("psh").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let stack_ref = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let next_token = if self.pos < self.tokens.len() {
                        self.tokens[self.pos].clone()
                    } else {
                        String::new()
                    };

                    if next_token == "+" || next_token == "-" || next_token == "*" || next_token == "/" {
                        let op_str = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                        let val_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                        let op = ArithmeticOp::from_str(&op_str).map_err(|_| {
                            self.create_error("InvalidOperator", 1006, &op_str)
                        })?;
                        let stack_name = if Self::is_variable(&stack_ref) {
                            stack_ref[1..stack_ref.len()-1].to_string()
                        } else {
                            stack_ref
                        };
                        instructions.push(Instruction::Arithmetic { stack: stack_name, operator: op, value: val_token });
                        instruction_line_numbers.push(current_line);
                    } else {
                        let val_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                        let is_var = Self::is_variable(&val_token);
                        let val_content = if is_var { val_token[1..val_token.len()-1].to_string() } else { val_token };
                        instructions.push(Instruction::Push(stack_ref, (val_content, is_var)));
                        instruction_line_numbers.push(current_line);
                    }
                }
                "pop" => {
                    self.consume("pop").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::Pop(stack));
                    instruction_line_numbers.push(current_line);
                }
                "out" => {
                    self.consume("out").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let id_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let is_var = Self::is_variable(&id_token);
                    let id_content = if is_var { id_token[1..id_token.len()-1].to_string() } else { id_token };
                    instructions.push(Instruction::Out((id_content, is_var)));
                    instruction_line_numbers.push(current_line);
                }
                "otn" => {
                    self.consume("otn").map_err(|_| self.create_error("ParseError", 1003, &cmd))?;
                    instructions.push(Instruction::PrintNewLine);
                    instruction_line_numbers.push(current_line);
                }
                "del" => {
                    self.consume("del").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let name = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::DeleteStack(name));
                    instruction_line_numbers.push(current_line);
                }
                "fnc" => {
                    self.consume("fnc").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let func_name = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    self.expect("{").map_err(|_| self.create_error("MissingBrace", 1004, &cmd))?;
                    let (body, body_lines) = self.parse_block_with_lines(&mut functions, &mut function_line_numbers).map_err(|_e| self.create_error("BlockParseError", 1005, &cmd))?;
                    functions.insert(func_name.clone(), body);
                    function_line_numbers.insert(func_name, body_lines);
                }
                "cal" => {
                    self.consume("cal").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let func_name = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::CallFunction(func_name));
                    instruction_line_numbers.push(current_line);
                }
                "jmp" => {
                    self.consume("jmp").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;

                    let left_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let left_is_var = Self::is_variable(&left_token);
                    let left_content = if left_is_var {
                        left_token[1..left_token.len()-1].to_string()
                    } else {
                        left_token
                    };

                    let right_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let right_is_var = Self::is_variable(&right_token);
                    let right_content = if right_is_var {
                        right_token[1..right_token.len()-1].to_string()
                    } else {
                        right_token
                    };

                    let op_str = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let op = ComparisonOp::from_str(&op_str).map_err(|_| {
                        self.create_error("InvalidOperator", 1006, &op_str)
                    })?;

                    self.consume("cal").map_err(|_| self.create_error("MissingCalKeyword", 1007, &cmd))?;
                    let target_func = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;

                    instructions.push(Instruction::ConditionalJump {
                        left_stack: (left_content, left_is_var),
                        right_stack: (right_content, right_is_var),
                        op,
                        target_func,
                    });
                    instruction_line_numbers.push(current_line);
                }
                "hcl" => {
                    self.consume("hcl").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let module_func = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;

                    let parts: Vec<&str> = module_func.splitn(2, '.').collect();
                    if parts.len() != 2 {
                        return Err(self.create_error("InvalidHostCallSyntax", 1008, &module_func));
                    }
                    let module = parts[0].to_string();
                    let func = parts[1].to_string();

                    let mut args = Vec::new();
                    while self.pos < self.tokens.len() {
                        let next = &self.tokens[self.pos];
                        if Self::is_keyword(next) || next == "}" {
                            break;
                        }
                        args.push(self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?);
                    }

                    instructions.push(Instruction::HostCall { module, func, args });
                    instruction_line_numbers.push(current_line);
                }
                "skt" => {
                    self.consume("skt").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let stack_ref = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let protocol = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let address = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let port_str = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let port: u16 = port_str.parse().map_err(|_| {
                        self.create_error("InvalidPortNumber", 1009, &port_str)
                    })?;
                    instructions.push(Instruction::Socket {
                        stack: stack_ref,
                        protocol,
                        address,
                        port,
                    });
                    instruction_line_numbers.push(current_line);
                }
                "snd" => {
                    self.consume("snd").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::Send { stack });
                    instruction_line_numbers.push(current_line);
                }
                "rcv" => {
                    self.consume("rcv").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::Receive { stack });
                    instruction_line_numbers.push(current_line);
                }
                "cls" => {
                    self.consume("cls").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::Close { stack });
                    instruction_line_numbers.push(current_line);
                }
                "pip" => {
                    self.consume("pip").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let source = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::Pipe { source, stack });
                    instruction_line_numbers.push(current_line);
                }
                // === inp 指令解析（顶层） ===
                "inp" => {
                    self.consume("inp").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    // 读取提示源：@变量@ 或 "字面量字符串"
                    let prompt_token = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    let prompt_is_var = Self::is_variable(&prompt_token);
                    let prompt_content = if prompt_is_var {
                        prompt_token[1..prompt_token.len()-1].to_string()
                    } else {
                        // 去掉引号
                        prompt_token.trim_matches('"').to_string()
                    };
                    // 读取目标栈名
                    let stack = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    instructions.push(Instruction::Input {
                        prompt_source: (prompt_content, prompt_is_var),
                        stack,
                    });
                    instruction_line_numbers.push(current_line);
                }
                // === arg 指令解析（顶层） ===
                "arg" => {
                    self.consume("arg").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let stack_ref = self.next_arg().map_err(|_| self.create_error("UnexpectedEnd", 1002, &cmd))?;
                    // 去除 @ 变量包裹符，获取纯栈名
                    let stack_name = if Self::is_variable(&stack_ref) {
                        stack_ref[1..stack_ref.len()-1].to_string()
                    } else {
                        stack_ref
                    };
                    instructions.push(Instruction::Arg(stack_name));
                    instruction_line_numbers.push(current_line);
                }
                "fle" => {
                    self.consume("fle").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let instr = self.parse_fle_instruction()
                        .map_err(|e| self.create_error("FileParseError", 1015, &e))?;
                    instructions.push(instr);
                    instruction_line_numbers.push(current_line);
                }
                "shm" => {
                    self.consume("shm").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let instr = self.parse_shm_instruction()
                        .map_err(|e| self.create_error("ShmParseError", 1016, &e))?;
                    instructions.push(instr);
                    instruction_line_numbers.push(current_line);
                }
                "jsn" => {
                    self.consume("jsn").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let instr = self.parse_jsn_instruction()
                        .map_err(|e| self.create_error("JsonParseError", 1017, &e))?;
                    instructions.push(instr);
                    instruction_line_numbers.push(current_line);
                }
                "clp" => {
                    self.consume("clp").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let instr = self.parse_clp_instruction()
                        .map_err(|e| self.create_error("ClipboardParseError", 1018, &e))?;
                    instructions.push(instr);
                    instruction_line_numbers.push(current_line);
                }
                "ldl" => {
                    self.consume("ldl").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let instr = self.parse_ldl_instruction()
                        .map_err(|e| self.create_error("LibraryParseError", 1019, &e))?;
                    instructions.push(instr);
                    instruction_line_numbers.push(current_line);
                }
                "lib" => {
                    self.consume("lib").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let instr = self.parse_lib_instruction()
                        .map_err(|e| self.create_error("LibraryParseError", 1019, &e))?;
                    instructions.push(instr);
                    instruction_line_numbers.push(current_line);
                }
                "stp" => {
                    self.consume("stp").map_err(|_| self.create_error("MissingArgument", 1001, &cmd))?;
                    let instr = self.parse_stp_instruction()
                        .map_err(|e| self.create_error("StopParseError", 1020, &e))?;
                    instructions.push(instr);
                    instruction_line_numbers.push(current_line);
                }
                _ => {
                    return Err(self.create_error("UnknownCommand", 1000, &cmd));
                }
                _ => {
                    return Err(self.create_error("UnknownCommand", 1000, &cmd));
                }
                _ => {
                    return Err(self.create_error("UnknownCommand", 1000, &cmd));
                }
            }
        }

        Ok(Program {
            instructions,
            functions,
            instruction_line_numbers,
            function_line_numbers,
            function_returns: HashMap::new(),
        })
    }

    fn consume(&mut self, expected: &str) -> Result<(), String> {
        if self.pos >= self.tokens.len() {
            return Err("Unexpected end of input".to_string());
        }
        if self.tokens[self.pos] != expected {
            return Err(format!("Expected '{}', got '{}'", expected, self.tokens[self.pos]));
        }
        self.pos += 1;
        Ok(())
    }

    fn next_arg(&mut self) -> Result<String, String> {
        if self.pos >= self.tokens.len() {
            return Err("Unexpected end of input, expected argument".to_string());
        }
        let arg = self.tokens[self.pos].clone();
        self.pos += 1;
        Ok(arg)
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        self.consume(token)
    }
}
