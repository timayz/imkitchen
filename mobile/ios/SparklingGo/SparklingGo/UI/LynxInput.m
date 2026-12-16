// Copyright 2025 The Sparkling Authors. All rights reserved.
// Licensed under the Apache License Version 2.0 that can be found in the
// LICENSE file in the root directory of this source tree.

#import "LynxInput.h"
#import <Lynx/LynxComponentRegistry.h>
#import <Lynx/LynxPropsProcessor.h>
#import <Lynx/LynxUIOwner.h>
#import "UIHelper.h"

@implementation LynxTextField

- (UIEditingInteractionConfiguration)editingInteractionConfiguration API_AVAILABLE(ios(13.0)) {
  return UIEditingInteractionConfigurationNone;
}

- (void)setPadding:(UIEdgeInsets)padding {
  _padding = padding;
  [self setNeedsLayout];
}

- (CGRect)textRectForBounds:(CGRect)bounds {
  CGFloat x = self.padding.left;
  CGFloat y = self.padding.top;
  CGFloat width = bounds.size.width - self.padding.left - self.padding.right;
  CGFloat height = bounds.size.height - self.padding.top - self.padding.bottom;

  return CGRectMake(x, y, width, height);
}

- (CGRect)editingRectForBounds:(CGRect)bounds {
  return [self textRectForBounds:bounds];
}
@end

@interface LynxInput ()

/// What `maxlength` says: the most characters the field takes, 0 for no
/// limit. Nil until it is set, when the field takes what the Android input
/// (`LynxInputComponent.kt`) takes by default.
@property(nonatomic, strong) NSNumber *maxLength;

@end

@implementation LynxInput

- (UITextField *)createView {
  UITextField *textField = [[LynxTextField alloc] init];
  textField.autoresizesSubviews = NO;
  textField.clipsToBounds = YES;
  textField.delegate = self;
  textField.secureTextEntry = NO;
  textField.font = [UIFont systemFontOfSize:14];
  [[NSNotificationCenter defaultCenter] addObserver:self
                                           selector:@selector(textFieldDidChange:)
                                               name:UITextFieldTextDidChangeNotification
                                             object:textField];

  return textField;
}

- (void)layoutDidFinished {
  self.view.padding = self.padding;
}

LYNX_PROP_SETTER("value", setValue, NSString *) { self.view.text = value; }

LYNX_PROP_SETTER("placeholder", setPlaceholder, NSString *) { self.view.placeholder = value; }

LYNX_PROP_SETTER("text-color", setTextColor, NSString *) {
  UIColor *textColor = [UIHelper colorWithHexString:value];
  self.view.textColor = textColor;

  UIColor *placeholderColor = [textColor colorWithAlphaComponent:0.25];
  if (@available(iOS 13.0, *)) {
    NSAttributedString *attributedPlaceholder = [[NSAttributedString alloc]
        initWithString:self.view.placeholder ?: @""
            attributes:@{NSForegroundColorAttributeName : placeholderColor}];
    self.view.attributedPlaceholder = attributedPlaceholder;
  } else {
    [self.view setValue:placeholderColor forKeyPath:@"_placeholderLabel.textColor"];
  }
}

/// `text` (default) | `password` | `email` | `url` | `number` | `digit` |
/// `tel`, as on Android. What is typed into an address or a password is left
/// as it is.
LYNX_PROP_SETTER("type", setType, NSString *) {
  UITextField *field = self.view;
  BOOL password = [value isEqualToString:@"password"];
  BOOL email = [value isEqualToString:@"email"];
  BOOL url = [value isEqualToString:@"url"];
  field.secureTextEntry = password;
  if (email) {
    field.keyboardType = UIKeyboardTypeEmailAddress;
  } else if (url) {
    field.keyboardType = UIKeyboardTypeURL;
  } else if ([value isEqualToString:@"number"]) {
    field.keyboardType = UIKeyboardTypeNumberPad;
  } else if ([value isEqualToString:@"digit"]) {
    field.keyboardType = UIKeyboardTypeDecimalPad;
  } else if ([value isEqualToString:@"tel"]) {
    field.keyboardType = UIKeyboardTypePhonePad;
  } else {
    field.keyboardType = UIKeyboardTypeDefault;
  }
  BOOL verbatim = password || email || url;
  field.autocapitalizationType =
      verbatim ? UITextAutocapitalizationTypeNone : UITextAutocapitalizationTypeSentences;
  field.autocorrectionType = verbatim ? UITextAutocorrectionTypeNo : UITextAutocorrectionTypeDefault;
  field.spellCheckingType = verbatim ? UITextSpellCheckingTypeNo : UITextSpellCheckingTypeDefault;
  if (password) {
    field.textContentType = UITextContentTypePassword;
  } else if (email) {
    field.textContentType = UITextContentTypeUsername;
  } else if (url) {
    field.textContentType = UITextContentTypeURL;
  } else {
    field.textContentType = nil;
  }
}

LYNX_PROP_SETTER("maxlength", setMaxlength, NSInteger) { self.maxLength = @(value); }

/// The keyboard's return key: `done` | `next` | `go` | `search` | `send`.
LYNX_PROP_SETTER("confirm-type", setConfirmType, NSString *) {
  UITextField *field = self.view;
  if ([value isEqualToString:@"next"]) {
    field.returnKeyType = UIReturnKeyNext;
  } else if ([value isEqualToString:@"go"]) {
    field.returnKeyType = UIReturnKeyGo;
  } else if ([value isEqualToString:@"search"]) {
    field.returnKeyType = UIReturnKeySearch;
  } else if ([value isEqualToString:@"send"]) {
    field.returnKeyType = UIReturnKeySend;
  } else {
    field.returnKeyType = UIReturnKeyDone;
  }
}

- (BOOL)textField:(UITextField *)textField
    shouldChangeCharactersInRange:(NSRange)range
                replacementString:(NSString *)string {
  NSInteger most = self.maxLength ? self.maxLength.integerValue : 140;
  if (most <= 0) {
    return YES;
  }
  NSString *text = textField.text ?: @"";
  if (range.location + range.length > text.length) {
    return NO;
  }
  return text.length - range.length + string.length <= (NSUInteger)most;
}

- (BOOL)textFieldShouldReturn:(UITextField *)textField {
  [self emitEvent:@"confirm" detail:@{@"value" : textField.text ?: @""}];
  [textField resignFirstResponder];
  return NO;
}

- (void)textFieldDidChange:(NSNotification *)notification {
  [self emitEvent:@"input"
           detail:@{
             @"value" : [self.view text] ?: @"",
           }];
}

LYNX_UI_METHOD(focus) {
  if ([self.view becomeFirstResponder]) {
    callback(kUIMethodSuccess, nil);
  } else {
    callback(kUIMethodUnknown, @"fail to focus");
  }
}

- (void)textFieldDidEndEditing:(UITextField *)textField {
  [self emitEvent:@"blur" detail:@{@"value" : [self.view text] ?: @""}];
}

- (void)emitEvent:(NSString *)name detail:(NSDictionary *)detail {
  LynxCustomEvent *eventInfo = [[LynxDetailEvent alloc] initWithName:name
                                                          targetSign:[self sign]
                                                              detail:detail];
  [self.context.eventEmitter dispatchCustomEvent:eventInfo];
}

@end
